//! Optional CLI runner fallbacks (`west flash`, `dfu-util`, `picotool`) for non-UF2 boards.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::{FlashError, FlashEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliRunnerKind {
    WestFlash,
    DfuUtil,
    Picotool,
}

impl CliRunnerKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::WestFlash => "west flash",
            Self::DfuUtil => "dfu-util",
            Self::Picotool => "picotool",
        }
    }

    pub fn binary(self) -> &'static str {
        match self {
            Self::WestFlash => "west",
            Self::DfuUtil => "dfu-util",
            Self::Picotool => "picotool",
        }
    }
}

pub fn detect_available_runners() -> Vec<CliRunnerKind> {
    let mut out = Vec::new();
    for (kind, arg) in [
        (CliRunnerKind::WestFlash, "--version"),
        (CliRunnerKind::DfuUtil, "--version"),
        (CliRunnerKind::Picotool, "version"),
    ] {
        let ok = Command::new(kind.binary())
            .arg(arg)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            out.push(kind);
        }
    }
    out
}

/// Runs a CLI flasher against a target firmware file or build directory.
pub fn run_cli_flash(
    runner: CliRunnerKind,
    target_path: &Path,
    emit: impl Fn(FlashEvent),
) -> Result<(), FlashError> {
    let mut cmd = Command::new(runner.binary());
    match runner {
        CliRunnerKind::WestFlash => {
            cmd.args(["flash", "-d"]).arg(target_path);
        }
        CliRunnerKind::DfuUtil => {
            cmd.args(["-a", "0", "-s", "0x08000000:leave", "-D"])
                .arg(target_path);
        }
        CliRunnerKind::Picotool => {
            cmd.args(["load", "-x"]).arg(target_path);
        }
    }

    emit(FlashEvent::Status(format!("Running {}...", runner.label())));
    let out = cmd.output()?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    for line in stdout.lines().chain(stderr.lines()) {
        if !line.trim().is_empty() {
            emit(FlashEvent::Log(line.to_string()));
        }
    }
    if out.status.success() {
        emit(FlashEvent::Completed {
            success: true,
            message: format!("{} completed successfully.", runner.label()),
        });
        Ok(())
    } else {
        Err(FlashError::Failed(format!(
            "{} exited with {}",
            runner.label(),
            out.status
        )))
    }
}
