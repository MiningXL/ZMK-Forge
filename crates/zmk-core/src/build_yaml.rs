//! Parser and serializer for ZMK `build.yaml` target matrices.

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum BuildYamlError {
    #[error("failed to parse build.yaml: {0}")]
    Parse(#[from] serde_yaml_ng::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplitRole {
    Unibody,
    Left,
    Right,
    SettingsReset,
}

impl SplitRole {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unibody => "Unibody",
            Self::Left => "Left Half",
            Self::Right => "Right Half",
            Self::SettingsReset => "Settings Reset",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BuildTarget {
    pub board: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shield: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
    #[serde(rename = "cmake-args", skip_serializing_if = "Option::is_none")]
    pub cmake_args: Option<String>,
    #[serde(rename = "artifact-name", skip_serializing_if = "Option::is_none")]
    pub artifact_name: Option<String>,
}

impl BuildTarget {
    /// Returns the explicit `artifact-name` or synthesizes ZMK's standard `{shield}-{board}` name.
    pub fn effective_artifact_name(&self) -> String {
        if let Some(name) = &self.artifact_name
            && !name.trim().is_empty()
        {
            return name.trim().to_string();
        }
        match &self.shield {
            Some(shield) if !shield.trim().is_empty() => {
                let s = shield.trim().replace(' ', "_");
                format!("{s}-{}", self.board.trim())
            }
            _ => self.board.trim().to_string(),
        }
    }

    /// Detects whether this build target is left half, right half, settings reset, or unibody.
    pub fn detect_split_role(&self) -> SplitRole {
        let hay = format!(
            "{} {} {}",
            self.shield.as_deref().unwrap_or(""),
            self.artifact_name.as_deref().unwrap_or(""),
            self.board
        )
        .to_lowercase();

        if hay.contains("settings_reset") || hay.contains("settings-reset") {
            SplitRole::SettingsReset
        } else if hay.contains("_left") || hay.contains("-left") || hay.ends_with(" left") {
            SplitRole::Left
        } else if hay.contains("_right") || hay.contains("-right") || hay.ends_with(" right") {
            SplitRole::Right
        } else {
            SplitRole::Unibody
        }
    }

    /// Returns a cloned target configured with ZMK Studio USB RPC enabled.
    /// Does not modify `settings_reset` targets or right peripheral halves unless explicitly wanted.
    pub fn with_studio_enabled(&self) -> Self {
        if self.detect_split_role() == SplitRole::SettingsReset {
            return self.clone();
        }
        let mut t = self.clone();
        let studio_snippet = "studio-rpc-usb-uart";
        match &mut t.snippet {
            Some(s) if !s.split_whitespace().any(|tok| tok == studio_snippet) => {
                s.push(' ');
                s.push_str(studio_snippet);
            }
            None => {
                t.snippet = Some(studio_snippet.to_string());
            }
            _ => {}
        }
        let studio_arg = "-DCONFIG_ZMK_STUDIO=y";
        match &mut t.cmake_args {
            Some(args) if !args.contains("CONFIG_ZMK_STUDIO=") => {
                args.push(' ');
                args.push_str(studio_arg);
            }
            None => {
                t.cmake_args = Some(studio_arg.to_string());
            }
            _ => {}
        }
        t
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BuildMatrix {
    #[serde(default)]
    pub include: Vec<BuildTarget>,
}

impl BuildMatrix {
    pub fn parse(yaml: &str) -> Result<Self, BuildYamlError> {
        let matrix: Self = serde_yaml_ng::from_str(yaml)?;
        Ok(matrix)
    }

    pub fn to_yaml(&self) -> Result<String, BuildYamlError> {
        let mut out = String::from("---\n");
        out.push_str(&serde_yaml_ng::to_string(self)?);
        Ok(out)
    }
}
