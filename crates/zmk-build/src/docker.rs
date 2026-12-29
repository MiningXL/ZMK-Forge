//! Docker / Podman containerized ZMK build backend with persistent west cache volume.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;

use zmk_core::build_yaml::BuildTarget;

use crate::{
    BuildError, BuildEvent, BuildOptions, BuiltArtifact, LogStream, command_exists, stream_process,
};

pub const DEFAULT_ZMK_IMAGE: &str = "zmkfirmware/zmk-build-arm:stable";
pub const DEFAULT_CACHE_VOLUME: &str = "zmk-forge-west-cache";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerRuntime {
    Docker,
    Podman,
}

impl ContainerRuntime {
    pub fn binary(self) -> &'static str {
        match self {
            Self::Docker => "docker",
            Self::Podman => "podman",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Docker => "Docker",
            Self::Podman => "Podman",
        }
    }
}

pub fn detect_container_runtime() -> Option<ContainerRuntime> {
    if command_exists("docker", &["--version"]) {
        Some(ContainerRuntime::Docker)
    } else if command_exists("podman", &["--version"]) {
        Some(ContainerRuntime::Podman)
    } else {
        None
    }
}

/// Builds the Docker/Podman argument list for compiling a single target inside the ZMK image.
/// Separated as a pure function so it is directly unit-testable.
pub fn build_docker_args(
    repo_root: &Path,
    artifacts_dir: &Path,
    cache_volume: &str,
    image: &str,
    target: &BuildTarget,
    pristine: bool,
) -> Vec<String> {
    let artifact_name = target.effective_artifact_name();
    let mut west_cmd = format!(
        "west build -s zmk/app -d build/{artifact_name} -b {}",
        shell_quote(&target.board)
    );
    if pristine {
        west_cmd.push_str(" -p");
    }
    if let Some(snippet) = &target.snippet {
        for s in snippet.split_whitespace() {
            west_cmd.push_str(&format!(" -S {}", shell_quote(s)));
        }
    }
    west_cmd.push_str(" -- -DZMK_CONFIG=/workspace/config-repo/config");
    if let Some(shield) = &target.shield
        && !shield.trim().is_empty()
    {
        west_cmd.push_str(&format!(" -DSHIELD={}", shell_quote(shield.trim())));
    }
    if let Some(cmake_args) = &target.cmake_args
        && !cmake_args.trim().is_empty()
    {
        west_cmd.push(' ');
        west_cmd.push_str(cmake_args.trim());
    }

    let script = format!(
        "set -e; \
         cd /workspace/zmk-app; \
         if [ ! -d .west ]; then \
           echo '[zmk-forge] Initializing west workspace (first build only)...'; \
           west init -l /workspace/config-repo/config; \
           west update; \
           west zephyr-export; \
         fi; \
         {west_cmd}; \
         if [ -f build/{artifact_name}/zephyr/zmk.uf2 ]; then cp build/{artifact_name}/zephyr/zmk.uf2 /workspace/out/{artifact_name}.uf2; \
         elif [ -f build/{artifact_name}/zephyr/zmk.hex ]; then cp build/{artifact_name}/zephyr/zmk.hex /workspace/out/{artifact_name}.hex; \
         elif [ -f build/{artifact_name}/zephyr/zmk.bin ]; then cp build/{artifact_name}/zephyr/zmk.bin /workspace/out/{artifact_name}.bin; fi"
    );

    vec![
        "run".to_string(),
        "--rm".to_string(),
        "-v".to_string(),
        format!("{}:/workspace/config-repo:ro", repo_root.display()),
        "-v".to_string(),
        format!("{}:/workspace/out", artifacts_dir.display()),
        "-v".to_string(),
        format!("{cache_volume}:/workspace/zmk-app"),
        image.to_string(),
        "bash".to_string(),
        "-lc".to_string(),
        script,
    ]
}

pub fn run_docker_build(
    opts: &BuildOptions,
    cancel: &AtomicBool,
    emit: impl Fn(BuildEvent) + Sync,
) -> Result<Vec<BuiltArtifact>, BuildError> {
    let runtime = detect_container_runtime()
        .ok_or_else(|| BuildError::Failed("Neither docker nor podman found in PATH".to_string()))?;

    let artifacts_dir = opts.artifacts_dir();
    fs::create_dir_all(&artifacts_dir)?;

    let targets = opts.effective_targets();
    if targets.is_empty() {
        return Err(BuildError::Failed("No build targets selected".to_string()));
    }

    emit(BuildEvent::Status(format!(
        "Building {} target(s) using {} ({})...",
        targets.len(),
        runtime.label(),
        opts.docker_image
    )));

    let mut built = Vec::new();
    for target in &targets {
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(BuildError::Cancelled);
        }
        let name = target.effective_artifact_name();
        emit(BuildEvent::TargetStarted {
            target: name.clone(),
        });
        emit(BuildEvent::LogLine {
            stream: LogStream::System,
            text: format!(
                "=== {} target: {name} ({}) ===",
                runtime.label(),
                target.board
            ),
        });

        let args = build_docker_args(
            &opts.repo_root,
            &artifacts_dir,
            &opts.docker_cache_volume,
            &opts.docker_image,
            target,
            opts.pristine,
        );
        let mut cmd = Command::new(runtime.binary());
        cmd.args(&args);

        let res = stream_process(cmd, cancel, &emit);
        match res {
            Ok(()) => {
                let artifact = find_built_artifact(&artifacts_dir, &name, target);
                if let Some(ref art) = artifact {
                    emit(BuildEvent::ArtifactReady(art.clone()));
                    built.push(art.clone());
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

fn find_built_artifact(
    artifacts_dir: &Path,
    name: &str,
    target: &BuildTarget,
) -> Option<BuiltArtifact> {
    for ext in ["uf2", "hex", "bin"] {
        let p = artifacts_dir.join(format!("{name}.{ext}"));
        if p.is_file() {
            let size_bytes = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            return Some(BuiltArtifact {
                target_name: name.to_string(),
                path: p,
                role: target.detect_split_role(),
                size_bytes,
            });
        }
    }
    None
}

fn shell_quote(s: &str) -> String {
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | '='))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}
