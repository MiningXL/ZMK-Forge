//! GitHub Actions remote ZMK build backend using `gh` CLI auth auto-detect or PAT via REST API.

use std::fs::{self, File};
use std::io::{Cursor, Read};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use reqwest::Client;
use serde::Deserialize;
use zmk_core::build_yaml::SplitRole;

use crate::git::{git_commit_and_push, git_status};
use crate::{BuildError, BuildEvent, BuildOptions, BuiltArtifact, LogStream};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitHubRepoRef {
    pub owner: String,
    pub repo: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthSource {
    GhCli,
    EnvToken,
    ManualPat,
}

impl AuthSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::GhCli => "gh CLI",
            Self::EnvToken => "GITHUB_TOKEN env",
            Self::ManualPat => "PAT",
        }
    }
}

/// Parses `owner/repo` from SSH or HTTPS GitHub remote URLs.
pub fn parse_github_remote(url: &str) -> Option<GitHubRepoRef> {
    let trimmed = url.trim().trim_end_matches('/');
    let path = if let Some(rest) = trimmed.strip_prefix("git@github.com:") {
        rest
    } else if let Some(rest) = trimmed.strip_prefix("ssh://git@github.com/") {
        rest
    } else if let Some(rest) = trimmed
        .strip_prefix("https://github.com/")
        .or_else(|| trimmed.strip_prefix("http://github.com/"))
    {
        rest
    } else {
        return None;
    };

    let clean = path.strip_suffix(".git").unwrap_or(path);
    let (owner, repo) = clean.split_once('/')?;
    let repo = repo.split('/').next()?;
    if owner.is_empty() || repo.is_empty() {
        return None;
    }
    Some(GitHubRepoRef {
        owner: owner.to_string(),
        repo: repo.to_string(),
    })
}

/// Resolves a GitHub token from `gh auth token`, `GITHUB_TOKEN`, or an explicit PAT.
pub fn resolve_github_token(explicit_pat: Option<&str>) -> Option<(String, AuthSource)> {
    if let Ok(out) = Command::new("gh").args(["auth", "token"]).output()
        && out.status.success()
    {
        let token = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !token.is_empty() {
            return Some((token, AuthSource::GhCli));
        }
    }

    if let Ok(token) = std::env::var("GITHUB_TOKEN") {
        let t = token.trim().to_string();
        if !t.is_empty() {
            return Some((t, AuthSource::EnvToken));
        }
    }

    if let Some(pat) = explicit_pat {
        let t = pat.trim().to_string();
        if !t.is_empty() {
            return Some((t, AuthSource::ManualPat));
        }
    }

    None
}

/// Extracts all `.uf2` / `.hex` / `.bin` files from a GitHub Actions artifact zip buffer.
pub fn extract_firmware_from_zip(
    zip_bytes: &[u8],
    output_dir: &Path,
) -> Result<Vec<BuiltArtifact>, BuildError> {
    fs::create_dir_all(output_dir)?;
    let reader = Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(reader)?;
    let mut extracted = Vec::new();

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name()?.to_string();
        let file_name = Path::new(&name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&name);
        let lower = file_name.to_lowercase();
        if !(lower.ends_with(".uf2") || lower.ends_with(".hex") || lower.ends_with(".bin")) {
            continue;
        }
        let dest = output_dir.join(file_name);
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf)?;
        let mut out_file = File::create(&dest)?;
        std::io::Write::write_all(&mut out_file, &buf)?;

        let role = if lower.contains("settings_reset") || lower.contains("settings-reset") {
            SplitRole::SettingsReset
        } else if lower.contains("left") {
            SplitRole::Left
        } else if lower.contains("right") {
            SplitRole::Right
        } else {
            SplitRole::Unibody
        };
        let target_name = Path::new(file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(file_name)
            .to_string();

        extracted.push(BuiltArtifact {
            target_name,
            path: dest,
            role,
            size_bytes: buf.len() as u64,
        });
    }

    Ok(extracted)
}

#[derive(Debug, Deserialize)]
struct RunsResponse {
    workflow_runs: Vec<WorkflowRun>,
}

#[derive(Debug, Deserialize)]
struct WorkflowRun {
    id: u64,
    status: String,
    conclusion: Option<String>,
    html_url: String,
}

#[derive(Debug, Deserialize)]
struct ArtifactsResponse {
    artifacts: Vec<GhArtifact>,
}

#[derive(Debug, Deserialize)]
struct GhArtifact {
    id: u64,
    name: String,
    expired: bool,
}

pub fn run_github_actions_build(
    opts: &BuildOptions,
    cancel: &AtomicBool,
    emit: impl Fn(BuildEvent) + Sync,
) -> Result<Vec<BuiltArtifact>, BuildError> {
    let status = git_status(&opts.repo_root)?;
    let remote = status
        .remote_url
        .as_deref()
        .ok_or_else(|| BuildError::Failed("No git 'origin' remote found in repository".into()))?;
    let repo_ref = parse_github_remote(remote).ok_or_else(|| {
        BuildError::Failed(format!("Origin URL is not a recognized GitHub repo: {remote}"))
    })?;

    let (token, auth_src) = resolve_github_token(opts.github_pat.as_deref()).ok_or_else(|| {
        BuildError::Failed(
            "No GitHub credentials found. Sign in with `gh auth login`, set GITHUB_TOKEN, or enter a PAT."
                .into(),
        )
    })?;

    emit(BuildEvent::LogLine {
        stream: LogStream::System,
        text: format!(
            "GitHub repo: {}/{} (auth: {})",
            repo_ref.owner,
            repo_ref.repo,
            auth_src.label()
        ),
    });

    if opts.github_push_before_build && !status.files.is_empty() {
        emit(BuildEvent::Status("Pushing local changes before build...".into()));
        let paths: Vec<String> = status.files.iter().map(|f| f.path.clone()).collect();
        let out = git_commit_and_push(&opts.repo_root, &paths, "Update ZMK configuration", true)?;
        emit(BuildEvent::LogLine {
            stream: LogStream::System,
            text: format!("Git push complete: {out}"),
        });
    }

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;

    rt.block_on(async {
        let client = Client::builder()
            .user_agent("zmk-forge/0.1")
            .build()?;

        let api_base = format!(
            "https://api.github.com/repos/{}/{}",
            repo_ref.owner, repo_ref.repo
        );

        emit(BuildEvent::Status(format!(
            "Dispatching workflow '{}' on branch '{}'...",
            opts.github_workflow, opts.github_branch
        )));

        let dispatch_url = format!(
            "{api_base}/actions/workflows/{}/dispatches",
            opts.github_workflow
        );
        let resp = client
            .post(&dispatch_url)
            .bearer_auth(&token)
            .header("Accept", "application/vnd.github+json")
            .json(&serde_json::json!({ "ref": opts.github_branch }))
            .send()
            .await?;

        if !resp.status().is_success() {
            let code = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(BuildError::Failed(format!(
                "workflow_dispatch failed ({code}): {body}"
            )));
        }

        // Wait briefly for GitHub to register the new run
        tokio::time::sleep(Duration::from_secs(3)).await;

        let mut run_id = None;
        for _ in 0..10 {
            if cancel.load(Ordering::SeqCst) {
                return Err(BuildError::Cancelled);
            }
            let runs_resp: RunsResponse = client
                .get(format!("{api_base}/actions/runs?per_page=5"))
                .bearer_auth(&token)
                .header("Accept", "application/vnd.github+json")
                .send()
                .await?
                .json()
                .await?;
            if let Some(first) = runs_resp.workflow_runs.first() {
                run_id = Some(first.id);
                emit(BuildEvent::LogLine {
                    stream: LogStream::System,
                    text: format!("Tracking workflow run #{}: {}", first.id, first.html_url),
                });
                break;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }

        let run_id = run_id
            .ok_or_else(|| BuildError::Failed("Could not find dispatched workflow run".into()))?;

        // Poll until completed
        let mut last_status = String::new();
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err(BuildError::Cancelled);
            }
            let run: WorkflowRun = client
                .get(format!("{api_base}/actions/runs/{run_id}"))
                .bearer_auth(&token)
                .header("Accept", "application/vnd.github+json")
                .send()
                .await?
                .json()
                .await?;

            if run.status != last_status {
                emit(BuildEvent::Status(format!(
                    "Workflow run #{run_id}: {}",
                    run.status
                )));
                emit(BuildEvent::LogLine {
                    stream: LogStream::Stdout,
                    text: format!("Run #{run_id} status: {}", run.status),
                });
                last_status = run.status.clone();
            }

            if run.status == "completed" {
                match run.conclusion.as_deref() {
                    Some("success") => break,
                    other => {
                        return Err(BuildError::Failed(format!(
                            "GitHub Actions run #{run_id} finished with conclusion: {}",
                            other.unwrap_or("unknown")
                        )));
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }

        // Download artifacts
        emit(BuildEvent::Status("Downloading firmware artifacts...".into()));
        let arts_resp: ArtifactsResponse = client
            .get(format!("{api_base}/actions/runs/{run_id}/artifacts"))
            .bearer_auth(&token)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await?
            .json()
            .await?;

        let artifacts_dir = opts.artifacts_dir();
        let mut all_artifacts = Vec::new();
        for art in arts_resp.artifacts.into_iter().filter(|a| !a.expired) {
            emit(BuildEvent::LogLine {
                stream: LogStream::System,
                text: format!("Downloading artifact '{}'...", art.name),
            });
            let bytes = client
                .get(format!("{api_base}/actions/artifacts/{}/zip", art.id))
                .bearer_auth(&token)
                .header("Accept", "application/vnd.github+json")
                .send()
                .await?
                .bytes()
                .await?;
            let extracted = extract_firmware_from_zip(&bytes, &artifacts_dir)?;
            for item in extracted {
                emit(BuildEvent::ArtifactReady(item.clone()));
                all_artifacts.push(item);
            }
        }

        Ok(all_artifacts)
    })
}
