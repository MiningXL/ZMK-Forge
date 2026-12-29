//! Multi-backend ZMK firmware compiler supporting Docker/Podman, local native `west`,
//! GitHub Actions remote builds (with `gh` CLI auto-detect or PAT), and safe Git helpers.

pub mod docker;
pub mod git;
pub mod github;
pub mod local_west;

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use zmk_core::build_yaml::{BuildTarget, SplitRole};

#[derive(Debug, Error)]
pub enum BuildError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("build failed: {0}")]
    Failed(String),
    #[error("build cancelled")]
    Cancelled,
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("git error: {0}")]
    Git(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildBackendKind {
    Docker,
    LocalWest,
    GitHubActions,
}

impl BuildBackendKind {
    pub const ALL: &'static [Self] = &[Self::Docker, Self::LocalWest, Self::GitHubActions];

    pub fn label(self) -> &'static str {
        match self {
            Self::Docker => "Docker / Podman",
            Self::LocalWest => "Local west",
            Self::GitHubActions => "GitHub Actions",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogStream {
    Stdout,
    Stderr,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuiltArtifact {
    pub target_name: String,
    pub path: PathBuf,
    pub role: SplitRole,
    pub size_bytes: u64,
}

#[derive(Debug, Clone)]
pub enum BuildEvent {
    Status(String),
    LogLine {
        stream: LogStream,
        text: String,
    },
    TargetStarted {
        target: String,
    },
    TargetFinished {
        target: String,
        artifact: Option<BuiltArtifact>,
        success: bool,
    },
    ArtifactReady(BuiltArtifact),
    Completed {
        artifacts: Vec<BuiltArtifact>,
        success: bool,
        error: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildOptions {
    pub backend: BuildBackendKind,
    pub repo_root: PathBuf,
    pub targets: Vec<BuildTarget>,
    pub enable_studio: bool,
    pub pristine: bool,
    // Docker / Podman options
    pub docker_image: String,
    pub docker_cache_volume: String,
    // Local west options
    pub local_zmk_app_dir: PathBuf,
    // GitHub Actions options
    pub github_pat: Option<String>,
    pub github_workflow: String,
    pub github_branch: String,
    pub github_push_before_build: bool,
}

impl BuildOptions {
    pub fn defaults_for_repo(repo_root: PathBuf, targets: Vec<BuildTarget>) -> Self {
        let home_zmk = std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join("zmk").join("app"))
            .unwrap_or_else(|| PathBuf::from("zmk/app"));
        Self {
            backend: BuildBackendKind::Docker,
            repo_root,
            targets,
            enable_studio: false,
            pristine: false,
            docker_image: docker::DEFAULT_ZMK_IMAGE.to_string(),
            docker_cache_volume: docker::DEFAULT_CACHE_VOLUME.to_string(),
            local_zmk_app_dir: home_zmk,
            github_pat: None,
            github_workflow: "build.yml".to_string(),
            github_branch: "main".to_string(),
            github_push_before_build: false,
        }
    }

    /// Returns targets with optional ZMK Studio snippet & CMake flag injected.
    pub fn effective_targets(&self) -> Vec<BuildTarget> {
        if self.enable_studio {
            self.targets
                .iter()
                .map(BuildTarget::with_studio_enabled)
                .collect()
        } else {
            self.targets.clone()
        }
    }

    pub fn artifacts_dir(&self) -> PathBuf {
        self.repo_root.join(".zmk-forge").join("artifacts")
    }
}

/// Handle to a running background build supporting cooperative cancellation.
pub struct BuildHandle {
    cancel: Arc<AtomicBool>,
    join: Option<thread::JoinHandle<()>>,
}

impl BuildHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    pub fn is_finished(&self) -> bool {
        self.join
            .as_ref()
            .is_some_and(thread::JoinHandle::is_finished)
    }
}

impl Drop for BuildHandle {
    fn drop(&mut self) {
        let _ = self.join.take();
    }
}

/// Probe of local build/auth tooling availability.
#[derive(Debug, Clone, Default)]
pub struct EnvironmentProbe {
    pub docker: Option<docker::ContainerRuntime>,
    pub west_found: bool,
    pub zephyr_base: Option<String>,
    pub gh_cli_found: bool,
    pub gh_authenticated: bool,
    pub git_found: bool,
    pub has_env_token: bool,
}

impl EnvironmentProbe {
    pub fn detect() -> Self {
        let docker = docker::detect_container_runtime();
        let west_found = command_exists("west", &["--version"]);
        let zephyr_base = std::env::var("ZEPHYR_BASE").ok();
        let gh_cli_found = command_exists("gh", &["--version"]);
        let gh_authenticated = gh_cli_found && command_exists("gh", &["auth", "status"]);
        let git_found = command_exists("git", &["--version"]);
        let has_env_token = std::env::var("GITHUB_TOKEN")
            .ok()
            .is_some_and(|s| !s.trim().is_empty());
        Self {
            docker,
            west_found,
            zephyr_base,
            gh_cli_found,
            gh_authenticated,
            git_found,
            has_env_token,
        }
    }
}

/// Starts a firmware build on a background thread and returns `(BuildHandle, Receiver<BuildEvent>)`.
pub fn start_build(
    opts: BuildOptions,
    on_event: Option<Box<dyn Fn() + Send + Sync + 'static>>,
) -> (BuildHandle, Receiver<BuildEvent>) {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel_worker = Arc::clone(&cancel);

    let emit = move |tx: &Sender<BuildEvent>, event: BuildEvent| {
        let _ = tx.send(event);
        if let Some(cb) = &on_event {
            cb();
        }
    };

    let join = thread::spawn(move || {
        let result = match opts.backend {
            BuildBackendKind::Docker => docker::run_docker_build(&opts, &cancel_worker, |ev| {
                emit(&tx, ev);
            }),
            BuildBackendKind::LocalWest => {
                local_west::run_local_west_build(&opts, &cancel_worker, |ev| {
                    emit(&tx, ev);
                })
            }
            BuildBackendKind::GitHubActions => {
                github::run_github_actions_build(&opts, &cancel_worker, |ev| {
                    emit(&tx, ev);
                })
            }
        };

        match result {
            Ok(artifacts) => {
                emit(
                    &tx,
                    BuildEvent::Completed {
                        artifacts,
                        success: true,
                        error: None,
                    },
                );
            }
            Err(BuildError::Cancelled) => {
                emit(
                    &tx,
                    BuildEvent::Completed {
                        artifacts: Vec::new(),
                        success: false,
                        error: Some("Build cancelled by user".to_string()),
                    },
                );
            }
            Err(err) => {
                emit(
                    &tx,
                    BuildEvent::Completed {
                        artifacts: Vec::new(),
                        success: false,
                        error: Some(err.to_string()),
                    },
                );
            }
        }
    });

    (
        BuildHandle {
            cancel,
            join: Some(join),
        },
        rx,
    )
}

/// Strips ANSI escape sequences (colors/cursor control) for clean GUI log rendering.
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

pub(crate) fn command_exists(bin: &str, args: &[&str]) -> bool {
    Command::new(bin)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

pub(crate) fn stream_process(
    mut cmd: Command,
    cancel: &AtomicBool,
    emit: &(impl Fn(BuildEvent) + Sync),
) -> Result<(), BuildError> {
    use std::io::{BufRead, BufReader};

    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn()?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let (line_tx, line_rx) = mpsc::channel::<(LogStream, String)>();

    let t_out = stdout.map(|s| {
        let tx = line_tx.clone();
        thread::spawn(move || {
            for line in BufReader::new(s).lines().map_while(Result::ok) {
                if tx.send((LogStream::Stdout, strip_ansi(&line))).is_err() {
                    break;
                }
            }
        })
    });
    let t_err = stderr.map(|s| {
        let tx = line_tx.clone();
        thread::spawn(move || {
            for line in BufReader::new(s).lines().map_while(Result::ok) {
                if tx.send((LogStream::Stderr, strip_ansi(&line))).is_err() {
                    break;
                }
            }
        })
    });
    drop(line_tx);

    loop {
        while let Ok((stream, text)) = line_rx.try_recv() {
            emit(BuildEvent::LogLine { stream, text });
        }
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            if let Some(t) = t_out {
                let _ = t.join();
            }
            if let Some(t) = t_err {
                let _ = t.join();
            }
            return Err(BuildError::Cancelled);
        }
        if let Some(status) = child.try_wait()? {
            for (stream, text) in line_rx.iter() {
                emit(BuildEvent::LogLine { stream, text });
            }
            if let Some(t) = t_out {
                let _ = t.join();
            }
            if let Some(t) = t_err {
                let _ = t.join();
            }
            if status.success() {
                return Ok(());
            } else {
                return Err(BuildError::Failed(format!(
                    "command exited with status {status}"
                )));
            }
        }
        thread::sleep(std::time::Duration::from_millis(40));
    }
}
