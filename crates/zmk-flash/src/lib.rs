//! UF2 bootloader detection (`INFO_UF2.TXT` + Linux `udisksctl` mount helper),
//! sequential split-keyboard flashing wizard, 1200-baud serial touch, and CLI fallbacks.

pub mod bootloader;
pub mod cli_runners;
pub mod uf2;

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use zmk_build::BuiltArtifact;
use zmk_core::build_yaml::SplitRole;

#[derive(Debug, Error)]
pub enum FlashError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("flash failed: {0}")]
    Failed(String),
    #[error("serial error: {0}")]
    Serial(#[from] serialport::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InfoUf2 {
    pub bootloader_version: Option<String>,
    pub model: Option<String>,
    pub board_id: Option<String>,
    pub raw: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Uf2Drive {
    pub mount_point: PathBuf,
    pub info: InfoUf2,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnmountedBootloader {
    pub device_path: String,
    pub label: String,
    pub fstype: String,
    pub size_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FlashEvent {
    Status(String),
    Progress(f32),
    Log(String),
    Completed { success: bool, message: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlashStepStatus {
    Pending,
    WaitForBootloader,
    Flashing,
    WaitForDisconnect,
    Done,
    Failed,
}

impl FlashStepStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "Pending",
            Self::WaitForBootloader => "Waiting for bootloader...",
            Self::Flashing => "Writing UF2...",
            Self::WaitForDisconnect => "Waiting for reboot...",
            Self::Done => "Done",
            Self::Failed => "Failed",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplitFlashStep {
    pub label: String,
    pub role: SplitRole,
    pub artifact_path: PathBuf,
    pub status: FlashStepStatus,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SplitFlashPlan {
    pub steps: Vec<SplitFlashStep>,
    pub current_index: usize,
}

impl SplitFlashPlan {
    pub fn current_step(&self) -> Option<&SplitFlashStep> {
        self.steps.get(self.current_index)
    }

    pub fn current_step_mut(&mut self) -> Option<&mut SplitFlashStep> {
        self.steps.get_mut(self.current_index)
    }

    pub fn is_complete(&self) -> bool {
        !self.steps.is_empty()
            && self
                .steps
                .iter()
                .all(|s| s.status == FlashStepStatus::Done)
    }

    pub fn advance(&mut self) {
        if let Some(cur) = self.steps.get_mut(self.current_index) {
            cur.status = FlashStepStatus::Done;
        }
        if self.current_index + 1 < self.steps.len() {
            self.current_index += 1;
            self.steps[self.current_index].status = FlashStepStatus::WaitForBootloader;
        }
    }

    pub fn reset(&mut self) {
        self.current_index = 0;
        for (i, s) in self.steps.iter_mut().enumerate() {
            s.status = if i == 0 {
                FlashStepStatus::WaitForBootloader
            } else {
                FlashStepStatus::Pending
            };
        }
    }
}

/// Builds a guided flash plan ordered cleanly:
/// (optional) `settings_reset` -> Left Half -> Right Half -> Unibody.
pub fn build_split_flash_plan(
    artifacts: &[BuiltArtifact],
    include_settings_reset: bool,
) -> SplitFlashPlan {
    let mut ordered: Vec<&BuiltArtifact> = Vec::new();
    let uf2s: Vec<&BuiltArtifact> = artifacts
        .iter()
        .filter(|a| {
            a.path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("uf2"))
        })
        .collect();

    if include_settings_reset {
        for a in &uf2s {
            if a.role == SplitRole::SettingsReset {
                ordered.push(*a);
            }
        }
    }
    for a in &uf2s {
        if a.role == SplitRole::Left {
            ordered.push(*a);
        }
    }
    for a in &uf2s {
        if a.role == SplitRole::Right {
            ordered.push(*a);
        }
    }
    for a in &uf2s {
        if a.role == SplitRole::Unibody {
            ordered.push(*a);
        }
    }

    let steps = ordered
        .into_iter()
        .enumerate()
        .map(|(i, a)| SplitFlashStep {
            label: format!("{} ({})", a.target_name, a.role.label()),
            role: a.role,
            artifact_path: a.path.clone(),
            status: if i == 0 {
                FlashStepStatus::WaitForBootloader
            } else {
                FlashStepStatus::Pending
            },
        })
        .collect();

    SplitFlashPlan {
        steps,
        current_index: 0,
    }
}
