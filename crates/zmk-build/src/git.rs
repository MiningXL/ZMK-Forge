//! Safe, non-destructive Git helpers scoped strictly to the open ZMK config repository.

use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::BuildError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitFileStatus {
    pub status_code: String,
    pub path: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GitRepoStatus {
    pub is_repo: bool,
    pub branch: String,
    pub remote_url: Option<String>,
    pub files: Vec<GitFileStatus>,
}

pub fn git_status(repo_root: &Path) -> Result<GitRepoStatus, BuildError> {
    let check = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["status", "--porcelain=v1", "-b"])
        .output();

    let output = match check {
        Ok(o) => o,
        Err(e) => return Err(BuildError::Git(format!("failed to run git: {e}"))),
    };

    if !output.status.success() {
        return Ok(GitRepoStatus::default());
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let mut branch = "HEAD".to_string();
    let mut files = Vec::new();

    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("## ") {
            branch = rest
                .split("...")
                .next()
                .unwrap_or("HEAD")
                .trim()
                .to_string();
        } else if line.len() >= 4 {
            let status_code = line[..2].trim().to_string();
            let path = line[3..].trim().to_string();
            files.push(GitFileStatus { status_code, path });
        }
    }

    let remote_url = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(["remote", "get-url", "origin"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty());

    Ok(GitRepoStatus {
        is_repo: true,
        branch,
        remote_url,
        files,
    })
}

pub fn git_diff(repo_root: &Path, file: Option<&str>) -> Result<String, BuildError> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(repo_root).arg("diff");
    if let Some(f) = file {
        cmd.arg("--").arg(f);
    }
    let out = cmd
        .output()
        .map_err(|e| BuildError::Git(format!("git diff failed: {e}")))?;
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Stages selected files, creates a commit, and optionally runs a standard non-force `git push`.
pub fn git_commit_and_push(
    repo_root: &Path,
    files: &[String],
    message: &str,
    push: bool,
) -> Result<String, BuildError> {
    let msg = message.trim();
    if msg.is_empty() {
        return Err(BuildError::Git("commit message cannot be empty".into()));
    }

    let mut log = String::new();

    if !files.is_empty() {
        let mut add = Command::new("git");
        add.arg("-C").arg(repo_root).arg("add").arg("--");
        for f in files {
            add.arg(f);
        }
        let add_out = add
            .output()
            .map_err(|e| BuildError::Git(format!("git add failed: {e}")))?;
        if !add_out.status.success() {
            return Err(BuildError::Git(
                String::from_utf8_lossy(&add_out.stderr).trim().to_string(),
            ));
        }

        let commit = Command::new("git")
            .arg("-C")
            .arg(repo_root)
            .args(["commit", "-m", msg])
            .output()
            .map_err(|e| BuildError::Git(format!("git commit failed: {e}")))?;
        if !commit.status.success() {
            return Err(BuildError::Git(
                String::from_utf8_lossy(&commit.stderr).trim().to_string(),
            ));
        }
        log.push_str(&String::from_utf8_lossy(&commit.stdout));
    }

    if push {
        let mut push_cmd = Command::new("git");
        push_cmd.arg("-C").arg(repo_root).arg("push");
        // Preserve smartcard SSH socket if configured, or fall back to standard env
        if std::env::var_os("SSH_AUTH_SOCK").is_none() {
            let smartcard = "/run/user/1000/gnupg/S.gpg-agent.ssh";
            if Path::new(smartcard).exists() {
                push_cmd.env("SSH_AUTH_SOCK", smartcard);
            }
        }
        let push_out = push_cmd
            .output()
            .map_err(|e| BuildError::Git(format!("git push failed: {e}")))?;
        if !push_out.status.success() {
            return Err(BuildError::Git(
                String::from_utf8_lossy(&push_out.stderr).trim().to_string(),
            ));
        }
        log.push_str(&String::from_utf8_lossy(&push_out.stderr));
    }

    Ok(log.trim().to_string())
}
