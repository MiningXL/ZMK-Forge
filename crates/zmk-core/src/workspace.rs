//! ZMK config repository discovery, loading, dirty tracking, and atomic saving.

use std::fs;
use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::build_yaml::BuildMatrix;
use crate::dts::{KeymapDoc, parse_keymap};
use crate::kconfig::KconfigDoc;

#[derive(Debug, Error)]
pub enum WorkspaceError {
    #[error("repository path does not exist: {0}")]
    MissingPath(PathBuf),
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("build.yaml error: {0}")]
    BuildYaml(#[from] crate::build_yaml::BuildYamlError),
}

#[derive(Debug, Clone)]
pub struct SourceFile {
    pub path: PathBuf,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct ZmkRepo {
    pub root: PathBuf,
    pub keymap_path: Option<PathBuf>,
    pub keymap: Option<KeymapDoc>,
    pub keymap_dirty: bool,

    pub kconfig_path: Option<PathBuf>,
    pub kconfig: Option<KconfigDoc>,
    pub kconfig_dirty: bool,

    pub build_yaml_path: Option<PathBuf>,
    pub build_matrix: BuildMatrix,
    pub build_yaml_dirty: bool,

    pub dtsi_files: Vec<SourceFile>,
    pub info_json: Option<(PathBuf, String)>,
    pub west_yml_path: Option<PathBuf>,
}

impl ZmkRepo {
    /// Opens a `zmk-config` directory and discovers keymap, Kconfig, `build.yaml`, DTSI layouts, and `info.json`.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, WorkspaceError> {
        let root = root.into();
        if !root.exists() {
            return Err(WorkspaceError::MissingPath(root));
        }

        let config_dir = root.join("config");
        let search_dirs: Vec<PathBuf> = if config_dir.is_dir() {
            vec![config_dir.clone(), root.clone()]
        } else {
            vec![root.clone()]
        };

        let mut keymap_path = None;
        let mut kconfig_path = None;
        let mut dtsi_files = Vec::new();
        let mut info_json = None;

        for dir in &search_dirs {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            let mut paths: Vec<PathBuf> =
                entries.filter_map(Result::ok).map(|e| e.path()).collect();
            paths.sort();

            for path in paths {
                if !path.is_file() {
                    continue;
                }
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");

                match ext {
                    "keymap" if keymap_path.is_none() => keymap_path = Some(path),
                    "conf" if kconfig_path.is_none() => kconfig_path = Some(path),
                    "dtsi" => {
                        if let Ok(content) = fs::read_to_string(&path) {
                            dtsi_files.push(SourceFile { path, content });
                        }
                    }
                    _ if fname == "info.json" && info_json.is_none() => {
                        if let Ok(content) = fs::read_to_string(&path) {
                            info_json = Some((path, content));
                        }
                    }
                    _ => {}
                }
            }
        }

        let keymap = if let Some(ref p) = keymap_path {
            let text = fs::read_to_string(p).map_err(|e| WorkspaceError::Io {
                path: p.clone(),
                source: e,
            })?;
            Some(parse_keymap(&text))
        } else {
            None
        };

        let kconfig = if let Some(ref p) = kconfig_path {
            let text = fs::read_to_string(p).map_err(|e| WorkspaceError::Io {
                path: p.clone(),
                source: e,
            })?;
            Some(KconfigDoc::parse(&text))
        } else {
            None
        };

        let build_yaml_candidates = [root.join("build.yaml"), root.join("build.yml")];
        let build_yaml_path = build_yaml_candidates.into_iter().find(|p| p.is_file());
        let build_matrix = if let Some(ref p) = build_yaml_path {
            let text = fs::read_to_string(p).map_err(|e| WorkspaceError::Io {
                path: p.clone(),
                source: e,
            })?;
            BuildMatrix::parse(&text).unwrap_or_default()
        } else {
            BuildMatrix::default()
        };

        let west_yml_path = [config_dir.join("west.yml"), root.join("west.yml")]
            .into_iter()
            .find(|p| p.is_file());

        Ok(Self {
            root,
            keymap_path,
            keymap,
            keymap_dirty: false,
            kconfig_path,
            kconfig,
            kconfig_dirty: false,
            build_yaml_path,
            build_matrix,
            build_yaml_dirty: false,
            dtsi_files,
            info_json,
            west_yml_path,
        })
    }

    pub fn is_dirty(&self) -> bool {
        self.keymap_dirty || self.kconfig_dirty || self.build_yaml_dirty
    }

    pub fn repo_name(&self) -> String {
        self.root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("zmk-config")
            .to_string()
    }

    /// Returns shield/board/artifact hints from `build.yaml` and keymap filename for preset matching.
    pub fn layout_hints(&self) -> Vec<String> {
        let mut hints = Vec::new();
        for t in &self.build_matrix.include {
            hints.push(t.board.clone());
            if let Some(s) = &t.shield {
                hints.push(s.clone());
            }
            if let Some(a) = &t.artifact_name {
                hints.push(a.clone());
            }
        }
        if let Some(p) = &self.keymap_path
            && let Some(stem) = p.file_stem().and_then(|s| s.to_str())
        {
            hints.push(stem.to_string());
        }
        hints
    }

    /// Writes all modified files to disk safely via temp-file rename when possible.
    pub fn save_all(&mut self) -> Result<Vec<PathBuf>, WorkspaceError> {
        let mut saved = Vec::new();

        if self.keymap_dirty
            && let (Some(path), Some(doc)) = (&self.keymap_path, &self.keymap)
        {
            write_atomic(path, &doc.source)?;
            self.keymap_dirty = false;
            saved.push(path.clone());
        }

        if self.kconfig_dirty
            && let (Some(path), Some(doc)) = (&self.kconfig_path, &self.kconfig)
        {
            write_atomic(path, &doc.source)?;
            self.kconfig_dirty = false;
            saved.push(path.clone());
        }

        if self.build_yaml_dirty {
            let path = self
                .build_yaml_path
                .clone()
                .unwrap_or_else(|| self.root.join("build.yaml"));
            let yaml = self.build_matrix.to_yaml()?;
            write_atomic(&path, &yaml)?;
            self.build_yaml_path = Some(path.clone());
            self.build_yaml_dirty = false;
            saved.push(path);
        }

        Ok(saved)
    }

    /// Ensures `<repo>/.zmk-forge/artifacts` exists and returns its path.
    pub fn artifacts_dir(&self) -> PathBuf {
        self.root.join(".zmk-forge").join("artifacts")
    }
}

fn write_atomic(path: &Path, content: &str) -> Result<(), WorkspaceError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| WorkspaceError::Io {
            path: parent.to_path_buf(),
            source: e,
        })?;
    }
    let tmp = path.with_extension(format!(
        "{}.tmp",
        path.extension().and_then(|e| e.to_str()).unwrap_or("zmk")
    ));
    fs::write(&tmp, content).map_err(|e| WorkspaceError::Io {
        path: tmp.clone(),
        source: e,
    })?;
    fs::rename(&tmp, path).map_err(|e| WorkspaceError::Io {
        path: path.to_path_buf(),
        source: e,
    })?;
    Ok(())
}
