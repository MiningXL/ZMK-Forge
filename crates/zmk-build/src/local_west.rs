//! Local native `west` compilation backend.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;

use zmk_core::build_yaml::BuildTarget;

use crate::{BuildError, BuildEvent, BuildOptions, BuiltArtifact, LogStream, stream_process};

/// Builds the `west build` argument vector for a target. Pure function for unit testing.
pub fn build_west_args(
    repo_root: &Path,
    build_dir: &Path,
    target: &BuildTarget,
    pristine: bool,
) -> Vec<String> {
    let config_dir = repo_root.join("config");
    let mut args = vec![
        "build".to_string(),
        "-d".to_string(),
        build_dir.display().to_string(),
        "-b".to_string(),
        target.board.clone(),
    ];
    if pristine {
        args.push("-p".to_string());
    }
    if let Some(snippet) = &target.snippet {
        for s in snippet.split_whitespace() {
            args.push("-S".to_string());
            args.push(s.to_string());
        }
    }
    args.push("--".to_string());
    args.push(format!("-DZMK_CONFIG={}", config_dir.display()));
    if let Some(shield) = &target.shield
        && !shield.trim().is_empty()
    {
        args.push(format!("-DSHIELD={}", shield.trim()));
    }
    if let Some(cmake_args) = &target.cmake_args {
        for tok in cmake_args.split_whitespace() {
            args.push(tok.to_string());
        }
    }
    args
}

pub fn run_local_west_build(
    opts: &BuildOptions,
    cancel: &AtomicBool,
    emit: impl Fn(BuildEvent) + Sync,
) -> Result<Vec<BuiltArtifact>, BuildError> {
    if !opts.local_zmk_app_dir.is_dir() {
        return Err(BuildError::Failed(format!(
            "Local ZMK app directory not found: {}",
            opts.local_zmk_app_dir.display()
        )));
    }

    let artifacts_dir = opts.artifacts_dir();
    fs::create_dir_all(&artifacts_dir)?;
    let targets = opts.effective_targets();
    if targets.is_empty() {
        return Err(BuildError::Failed("No build targets selected".to_string()));
    }

    emit(BuildEvent::Status(format!(
        "Building {} target(s) with local west...",
        targets.len()
    )));

    let mut built = Vec::new();
    for target in &targets {
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(BuildError::Cancelled);
        }
        let name = target.effective_artifact_name();
        let build_dir = opts.repo_root.join(".zmk-forge").join("build").join(&name);

        emit(BuildEvent::TargetStarted {
            target: name.clone(),
        });
        emit(BuildEvent::LogLine {
            stream: LogStream::System,
            text: format!("=== west build target: {name} ({}) ===", target.board),
        });

        let args = build_west_args(&opts.repo_root, &build_dir, target, opts.pristine);
        let mut cmd = Command::new("west");
        cmd.current_dir(&opts.local_zmk_app_dir).args(&args);

        match stream_process(cmd, cancel, &emit) {
            Ok(()) => {
                let mut artifact = None;
                for ext in ["uf2", "hex", "bin"] {
                    let src = build_dir.join("zephyr").join(format!("zmk.{ext}"));
                    if src.is_file() {
                        let dest = artifacts_dir.join(format!("{name}.{ext}"));
                        fs::copy(&src, &dest)?;
                        let size_bytes = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
                        let art = BuiltArtifact {
                            target_name: name.clone(),
                            path: dest,
                            role: target.detect_split_role(),
                            size_bytes,
                        };
                        emit(BuildEvent::ArtifactReady(art.clone()));
                        built.push(art.clone());
                        artifact = Some(art);
                        break;
                    }
                }
                emit(BuildEvent::TargetFinished {
                    target: name,
                    artifact,
                    success: true,
                });
            }
            Err(BuildError::Cancelled) => return Err(BuildError::Cancelled),
            Err(e) => {
                emit(BuildEvent::TargetFinished {
                    target: name,
                    artifact: None,
                    success: false,
                });
                return Err(e);
            }
        }
    }
    Ok(built)
}
