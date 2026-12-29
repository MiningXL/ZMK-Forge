//! Root application state, background worker polling, shortcuts, and layout orchestration.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use egui::{Key, KeyboardShortcut, Modifiers};
use zmk_build::git::{GitRepoStatus, git_status};
use zmk_build::{
    BuildBackendKind, BuildEvent, BuildHandle, BuildOptions, BuiltArtifact, EnvironmentProbe,
    LogStream,
};
use zmk_core::Diagnostic;
use zmk_core::dts::model::Binding;
use zmk_core::dts::parse_keymap;
use zmk_core::kconfig::KconfigDoc;
use zmk_core::layout::{PhysicalLayout, resolve_layout};
use zmk_core::validation::validate_repo;
use zmk_core::workspace::ZmkRepo;
use zmk_flash::bootloader::{SerialDeviceInfo, list_serial_devices};
use zmk_flash::cli_runners::CliRunnerKind;
use zmk_flash::{SplitFlashPlan, Uf2Drive, UnmountedBootloader, build_split_flash_plan};
use zmk_studio::{StudioDeviceInfo, StudioEvent, StudioSnapshot, StudioWorkerHandle};

use crate::theme::{ThemeKind, apply_theme};
use crate::undo::{HistorySnapshot, UndoStack};
use crate::views;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveTab {
    Keymap,
    Combos,
    Macros,
    Behaviors,
    Kconfig,
    Build,
    Flash,
    Studio,
    Git,
    RawDts,
}

impl ActiveTab {
    pub const ALL: &'static [Self] = &[
        Self::Keymap,
        Self::Combos,
        Self::Macros,
        Self::Behaviors,
        Self::Kconfig,
        Self::Build,
        Self::Flash,
        Self::Studio,
        Self::Git,
        Self::RawDts,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Keymap => "Keymap",
            Self::Combos => "Combos",
            Self::Macros => "Macros",
            Self::Behaviors => "Behaviors",
            Self::Kconfig => "Kconfig",
            Self::Build => "Build & Targets",
            Self::Flash => "Flash",
            Self::Studio => "Studio Live",
            Self::Git => "Git & Actions",
            Self::RawDts => "Raw DTS",
        }
    }
}

const PERSIST_KEY: &str = "zmk_forge_prefs_v1";
const MAX_RECENT_REPOS: usize = 10;

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct PersistedPrefs {
    last_repo: Option<PathBuf>,
    recent_repos: Vec<PathBuf>,
    theme: Option<ThemeKind>,
}

/// Resolves a bundled sample fixture directory across AppImage, installed FHS, and local checkout paths.
pub fn resolve_fixture_path(name: &str) -> PathBuf {
    if let Some(dir) = std::env::var_os("ZMK_FORGE_FIXTURES_DIR") {
        let candidate = PathBuf::from(dir).join(name);
        if candidate.is_dir() {
            return candidate;
        }
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(exe_dir) = exe.parent()
    {
        let candidate = exe_dir
            .join("..")
            .join("share")
            .join("zmk-forge")
            .join("fixtures")
            .join(name);
        if candidate.is_dir() {
            return candidate;
        }
    }
    PathBuf::from("fixtures").join(name)
}

/// Inserts `path` at the front of `list`, removing duplicates and capping at `MAX_RECENT_REPOS`.
pub fn record_recent_repo(list: &mut Vec<PathBuf>, path: PathBuf) {
    list.retain(|p| p != &path);
    list.insert(0, path);
    list.truncate(MAX_RECENT_REPOS);
}

#[derive(Debug, Clone)]
pub enum DialogResult {
    OpenRepo(Option<PathBuf>),
    PickUf2(Option<PathBuf>),
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub message: String,
    pub is_error: bool,
    pub expires_at: Instant,
}

#[derive(Debug, Clone)]
pub struct BuildLogLine {
    pub stream: LogStream,
    pub text: String,
}

pub struct ZmkForgeApp {
    pub theme: ThemeKind,
    pub active_tab: ActiveTab,
    pub repo: Option<ZmkRepo>,
    pub layout: PhysicalLayout,
    pub forced_preset: Option<String>,
    pub grid_cols: usize,
    pub grid_split_gap: bool,

    pub diagnostics: Vec<Diagnostic>,
    pub show_diagnostics_window: bool,
    pub undo: UndoStack,

    // Keymap editor state
    pub active_layer: usize,
    pub selected_key: Option<usize>,
    pub show_key_indices: bool,
    pub show_split_raw_dts: bool,
    pub capture_next_key: bool,
    pub keycode_search: String,
    pub keycode_category_idx: usize,
    pub raw_binding_draft: String,
    pub raw_keymap_draft: String,
    pub raw_kconfig_draft: String,
    pub show_raw_kconfig: bool,
    pub kconfig_search: String,

    // Canvas pan/zoom
    pub canvas_zoom: f32,
    pub canvas_pan: egui::Vec2,
    pub canvas_fit_pending_frames: u8,
    pub canvas_user_transformed: bool,
    pub canvas_last_rect_size: egui::Vec2,

    // Combo editor state
    pub selected_combo: Option<usize>,
    pub combo_pick_mode: bool,
    pub combo_draft_name: String,
    pub combo_draft_positions: HashSet<u32>,
    pub combo_draft_binding: String,
    pub combo_draft_timeout: String,
    pub combo_draft_idle: String,
    pub combo_draft_layers: String,

    // Macro editor state
    pub selected_macro: Option<usize>,
    pub macro_draft_name: String,
    pub macro_draft_wait: String,
    pub macro_draft_tap: String,
    pub macro_draft_steps: Vec<String>,
    pub macro_new_step: String,

    // Behavior editor state
    pub selected_behavior: Option<usize>,
    pub beh_draft_name: String,
    pub beh_draft_kind: usize,
    pub beh_draft_flavor: String,
    pub beh_draft_tapping_term: String,
    pub beh_draft_quick_tap: String,
    pub beh_draft_idle: String,
    pub beh_draft_bindings: String,
    pub beh_draft_hold_positions: String,
    pub beh_draft_mods: String,

    // Build subsystem state
    pub env_probe: EnvironmentProbe,
    pub build_backend: BuildBackendKind,
    pub build_selected_targets: HashSet<usize>,
    pub build_enable_studio: bool,
    pub build_pristine: bool,
    pub build_docker_image: String,
    pub build_docker_volume: String,
    pub build_local_zmk_dir: String,
    pub build_gh_pat: String,
    pub build_gh_workflow: String,
    pub build_gh_branch: String,
    pub build_gh_push: bool,
    pub build_status: String,
    pub build_logs: Vec<BuildLogLine>,
    pub build_artifacts: Vec<BuiltArtifact>,
    pub build_handle: Option<BuildHandle>,
    pub build_rx: Option<Receiver<BuildEvent>>,

    // Flash subsystem state
    pub uf2_drives: Vec<Uf2Drive>,
    pub unmounted_bootloaders: Vec<UnmountedBootloader>,
    pub serial_ports: Vec<SerialDeviceInfo>,
    pub selected_touch_port: Option<String>,
    pub cli_runners: Vec<CliRunnerKind>,
    pub flash_include_reset: bool,
    pub split_flash_plan: SplitFlashPlan,
    pub flash_single_path: String,
    pub flash_status: String,
    pub flash_progress: f32,
    pub flash_logs: Vec<String>,
    pub flash_rx: Option<Receiver<zmk_flash::FlashEvent>>,
    pub last_device_poll: Instant,

    // Studio Live RPC state
    pub studio_worker: StudioWorkerHandle,
    pub studio_devices: Vec<StudioDeviceInfo>,
    pub studio_snapshot: Option<StudioSnapshot>,
    pub studio_status: String,
    pub studio_live_sync: bool,

    // Git state
    pub git_status: GitRepoStatus,
    pub git_selected_file: Option<String>,
    pub git_diff_text: String,
    pub git_commit_msg: String,

    // Rename layer modal
    pub rename_layer_draft: Option<(usize, String)>,

    // Non-blocking file/folder dialog receiver
    pub dialog_rx: Option<Receiver<DialogResult>>,

    // Persisted repo history
    pub last_repo: Option<PathBuf>,
    pub recent_repos: Vec<PathBuf>,

    // Toasts
    pub toasts: Vec<Toast>,
}

impl ZmkForgeApp {
    pub fn new(cc: &eframe::CreationContext<'_>, cli_path: Option<PathBuf>) -> Self {
        let mut prefs: PersistedPrefs = cc
            .storage
            .and_then(|s| s.get_string(PERSIST_KEY))
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        prefs.recent_repos.retain(|p| p.is_dir());

        let theme = prefs.theme.unwrap_or(ThemeKind::Dark);
        apply_theme(&cc.egui_ctx, theme);

        let ctx_clone = cc.egui_ctx.clone();
        let studio_worker = StudioWorkerHandle::spawn(Some(Box::new(move || {
            ctx_clone.request_repaint();
        })));

        let home_zmk = std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join("zmk").join("app"))
            .unwrap_or_else(|| PathBuf::from("zmk/app"))
            .display()
            .to_string();

        let env_probe = EnvironmentProbe::detect();
        let cli_runners = zmk_flash::cli_runners::detect_available_runners();
        let default_backend = if env_probe.docker.is_some() {
            BuildBackendKind::Docker
        } else if env_probe.west_found {
            BuildBackendKind::LocalWest
        } else {
            BuildBackendKind::GitHubActions
        };

        let mut app = Self {
            theme,
            active_tab: ActiveTab::Keymap,
            repo: None,
            layout: resolve_layout(None, None, 42, Some("corne42"), 12, true),
            forced_preset: None,
            grid_cols: 12,
            grid_split_gap: true,
            diagnostics: Vec::new(),
            show_diagnostics_window: false,
            undo: UndoStack::default(),
            active_layer: 0,
            selected_key: Some(0),
            show_key_indices: false,
            show_split_raw_dts: false,
            capture_next_key: false,
            keycode_search: String::new(),
            keycode_category_idx: 0,
            raw_binding_draft: String::new(),
            raw_keymap_draft: String::new(),
            raw_kconfig_draft: String::new(),
            show_raw_kconfig: false,
            kconfig_search: String::new(),
            canvas_zoom: 1.0,
            canvas_pan: egui::Vec2::ZERO,
            canvas_fit_pending_frames: 4,
            canvas_user_transformed: false,
            canvas_last_rect_size: egui::Vec2::ZERO,
            selected_combo: None,
            combo_pick_mode: false,
            combo_draft_name: "new_combo".into(),
            combo_draft_positions: HashSet::new(),
            combo_draft_binding: "&kp ESC".into(),
            combo_draft_timeout: "40".into(),
            combo_draft_idle: String::new(),
            combo_draft_layers: String::new(),
            selected_macro: None,
            macro_draft_name: "new_macro".into(),
            macro_draft_wait: "20".into(),
            macro_draft_tap: "20".into(),
            macro_draft_steps: vec!["&kp H".into(), "&kp I".into()],
            macro_new_step: "&kp A".into(),
            selected_behavior: None,
            beh_draft_name: "custom_ht".into(),
            beh_draft_kind: 0,
            beh_draft_flavor: "balanced".into(),
            beh_draft_tapping_term: "200".into(),
            beh_draft_quick_tap: "150".into(),
            beh_draft_idle: "125".into(),
            beh_draft_bindings: "&kp, &kp".into(),
            beh_draft_hold_positions: String::new(),
            beh_draft_mods: "MOD_LSFT".into(),
            env_probe,
            build_backend: default_backend,
            build_selected_targets: HashSet::new(),
            build_enable_studio: false,
            build_pristine: false,
            build_docker_image: zmk_build::docker::DEFAULT_ZMK_IMAGE.into(),
            build_docker_volume: zmk_build::docker::DEFAULT_CACHE_VOLUME.into(),
            build_local_zmk_dir: home_zmk,
            build_gh_pat: String::new(),
            build_gh_workflow: "build.yml".into(),
            build_gh_branch: "main".into(),
            build_gh_push: false,
            build_status: "Idle".into(),
            build_logs: Vec::new(),
            build_artifacts: Vec::new(),
            build_handle: None,
            build_rx: None,
            uf2_drives: Vec::new(),
            unmounted_bootloaders: Vec::new(),
            serial_ports: Vec::new(),
            selected_touch_port: None,
            cli_runners,
            flash_include_reset: false,
            split_flash_plan: SplitFlashPlan::default(),
            flash_single_path: String::new(),
            flash_status: "Idle".into(),
            flash_progress: 0.0,
            flash_logs: Vec::new(),
            flash_rx: None,
            last_device_poll: Instant::now() - Duration::from_secs(10),
            studio_worker,
            studio_devices: Vec::new(),
            studio_snapshot: None,
            studio_status: "Disconnected".into(),
            studio_live_sync: true,
            git_status: GitRepoStatus::default(),
            git_selected_file: None,
            git_diff_text: String::new(),
            git_commit_msg: "Update ZMK keymap configuration".into(),
            rename_layer_draft: None,
            dialog_rx: None,
            last_repo: prefs.last_repo.clone(),
            recent_repos: prefs.recent_repos.clone(),
            toasts: Vec::new(),
        };

        let initial_path = cli_path
            .or_else(|| prefs.last_repo.filter(|p| p.is_dir()))
            .or_else(|| {
                let bundled = resolve_fixture_path("corne-split");
                bundled.is_dir().then_some(bundled)
            });

        if let Some(path) = initial_path {
            app.open_repo(path);
        }

        app.poll_hardware_devices();
        app
    }

    pub fn toast(&mut self, msg: impl Into<String>, is_error: bool) {
        self.toasts.push(Toast {
            message: msg.into(),
            is_error,
            expires_at: Instant::now() + Duration::from_secs(4),
        });
    }

    pub fn open_repo(&mut self, path: PathBuf) {
        let canonical = std::fs::canonicalize(&path).unwrap_or(path);
        match ZmkRepo::open(&canonical) {
            Ok(repo) => {
                let target_count = repo.build_matrix.include.len();
                self.build_selected_targets = (0..target_count).collect();
                self.raw_keymap_draft = repo
                    .keymap
                    .as_ref()
                    .map(|d| d.source.clone())
                    .unwrap_or_default();
                self.raw_kconfig_draft = repo
                    .kconfig
                    .as_ref()
                    .map(|k| k.source.clone())
                    .unwrap_or_default();
                self.forced_preset = None;
                self.active_layer = 0;
                self.selected_key = Some(0);
                self.undo.clear();
                self.repo = Some(repo);
                self.last_repo = Some(canonical.clone());
                record_recent_repo(&mut self.recent_repos, canonical.clone());
                self.refresh_layout_and_validation();
                self.sync_raw_binding_draft();
                self.refresh_git_status();
                self.canvas_user_transformed = false;
                self.canvas_fit_pending_frames = 4;
                self.toast(format!("Opened {}", canonical.display()), false);
            }
            Err(e) => {
                self.toast(format!("Failed to open repo: {e}"), true);
            }
        }
    }

    pub fn clear_recent_repos(&mut self) {
        self.recent_repos.clear();
        self.toast("Cleared recent repositories.", false);
    }

    pub fn refresh_layout_and_validation(&mut self) {
        let key_count = self
            .repo
            .as_ref()
            .and_then(|r| r.keymap.as_ref())
            .and_then(|d| d.layers.get(self.active_layer).or_else(|| d.layers.first()))
            .map(|l| l.bindings.len())
            .unwrap_or(42);
        let studio_layout = self
            .studio_snapshot
            .as_ref()
            .and_then(StudioSnapshot::active_layout);
        self.layout = resolve_layout(
            studio_layout,
            self.repo.as_ref(),
            key_count,
            self.forced_preset.as_deref(),
            self.grid_cols,
            self.grid_split_gap,
        );
        if let Some(repo) = &self.repo {
            self.diagnostics = validate_repo(repo, &self.layout);
        } else {
            self.diagnostics.clear();
        }
    }

    pub fn snapshot_history(&self, description: impl Into<String>) -> HistorySnapshot {
        HistorySnapshot {
            description: description.into(),
            keymap_source: self
                .repo
                .as_ref()
                .and_then(|r| r.keymap.as_ref())
                .map(|d| d.source.clone()),
            kconfig_source: self
                .repo
                .as_ref()
                .and_then(|r| r.kconfig.as_ref())
                .map(|k| k.source.clone()),
            build_yaml: self
                .repo
                .as_ref()
                .and_then(|r| r.build_matrix.to_yaml().ok()),
        }
    }

    pub fn restore_snapshot(&mut self, snap: HistorySnapshot) {
        let Some(repo) = &mut self.repo else { return };
        if let Some(src) = snap.keymap_source {
            repo.keymap = Some(parse_keymap(&src));
            repo.keymap_dirty = true;
            self.raw_keymap_draft = src;
        }
        if let Some(ksrc) = snap.kconfig_source {
            repo.kconfig = Some(KconfigDoc::parse(&ksrc));
            repo.kconfig_dirty = true;
            self.raw_kconfig_draft = ksrc;
        }
        if let Some(byaml) = snap.build_yaml
            && let Ok(mat) = zmk_core::build_yaml::BuildMatrix::parse(&byaml)
        {
            repo.build_matrix = mat;
            repo.build_yaml_dirty = true;
        }
        self.refresh_layout_and_validation();
        self.sync_raw_binding_draft();
    }

    pub fn perform_undo(&mut self) {
        let cur = self.snapshot_history("redo");
        if let Some(prev) = self.undo.undo(cur) {
            let label = prev.description.clone();
            self.restore_snapshot(prev);
            self.toast(format!("Undid: {label}"), false);
        }
    }

    pub fn perform_redo(&mut self) {
        let cur = self.snapshot_history("undo");
        if let Some(next) = self.undo.redo(cur) {
            let label = next.description.clone();
            self.restore_snapshot(next);
            self.toast(format!("Redid: {label}"), false);
        }
    }

    pub fn save_repo(&mut self) {
        let Some(repo) = &mut self.repo else { return };
        match repo.save_all() {
            Ok(files) => {
                if files.is_empty() {
                    self.toast("All files already saved.", false);
                } else {
                    self.toast(format!("Saved {} file(s).", files.len()), false);
                }
                self.refresh_git_status();
            }
            Err(e) => self.toast(format!("Save failed: {e}"), true),
        }
    }

    pub fn sync_raw_binding_draft(&mut self) {
        let Some(key_idx) = self.selected_key else {
            self.raw_binding_draft.clear();
            return;
        };
        if let Some(doc) = self.repo.as_ref().and_then(|r| r.keymap.as_ref())
            && let Some(binding) = doc
                .layers
                .get(self.active_layer)
                .and_then(|l| l.bindings.get(key_idx))
        {
            self.raw_binding_draft = binding.to_dts();
        }
    }

    pub fn apply_binding_to_selected(&mut self, binding: Binding) {
        let Some(key_idx) = self.selected_key else {
            return;
        };
        let dts = binding.to_dts();
        let snap = self.snapshot_history(format!("Bind key #{key_idx} to {dts}"));
        let layer_idx = self.active_layer;

        let mut patched = false;
        if let Some(repo) = &mut self.repo
            && let Some(doc) = &mut repo.keymap
        {
            match doc.set_binding(layer_idx, key_idx, &binding) {
                Ok(()) => {
                    repo.keymap_dirty = true;
                    self.raw_keymap_draft = doc.source.clone();
                    self.raw_binding_draft = dts.clone();
                    patched = true;
                }
                Err(e) => self.toast(format!("Patch error: {e}"), true),
            }
        }
        if patched {
            self.undo.push(snap);
            self.refresh_layout_and_validation();
        }

        // Push immediately to live ZMK Studio device when unlocked and sync enabled
        if self.studio_live_sync
            && let Some(st) = &self.studio_snapshot
            && st.lock_state == zmk_studio::StudioLockState::Unlocked
            && let Some(layer) = st.layers.get(layer_idx)
        {
            self.studio_worker
                .send(zmk_studio::StudioCommand::SetLayerBinding {
                    layer_id: layer.id,
                    key_position: key_idx,
                    dts_binding: dts,
                });
        }
    }

    pub fn start_build(&mut self, ctx: &egui::Context) {
        let Some((repo_root, is_dirty)) =
            self.repo.as_ref().map(|r| (r.root.clone(), r.is_dirty()))
        else {
            self.toast("Open a ZMK repository first.", true);
            return;
        };
        if is_dirty {
            self.save_repo();
        }
        let targets: Vec<_> = self
            .repo
            .as_ref()
            .unwrap()
            .build_matrix
            .include
            .iter()
            .enumerate()
            .filter(|(i, _)| self.build_selected_targets.contains(i))
            .map(|(_, t)| t.clone())
            .collect();
        if targets.is_empty() {
            self.toast("Select at least one build target.", true);
            return;
        }

        let mut opts = BuildOptions::defaults_for_repo(repo_root, targets);
        opts.backend = self.build_backend;
        opts.enable_studio = self.build_enable_studio;
        opts.pristine = self.build_pristine;
        opts.docker_image = self.build_docker_image.clone();
        opts.docker_cache_volume = self.build_docker_volume.clone();
        opts.local_zmk_app_dir = PathBuf::from(&self.build_local_zmk_dir);
        opts.github_pat = if self.build_gh_pat.trim().is_empty() {
            None
        } else {
            Some(self.build_gh_pat.clone())
        };
        opts.github_workflow = self.build_gh_workflow.clone();
        opts.github_branch = self.build_gh_branch.clone();
        opts.github_push_before_build = self.build_gh_push;

        self.build_logs.clear();
        self.build_status = "Starting build...".into();
        let repaint = ctx.clone();
        let (handle, rx) =
            zmk_build::start_build(opts, Some(Box::new(move || repaint.request_repaint())));
        self.build_handle = Some(handle);
        self.build_rx = Some(rx);
        self.active_tab = ActiveTab::Build;
    }

    pub fn rebuild_split_flash_plan(&mut self) {
        self.split_flash_plan =
            build_split_flash_plan(&self.build_artifacts, self.flash_include_reset);
    }

    pub fn poll_hardware_devices(&mut self) {
        self.uf2_drives = zmk_flash::uf2::scan_uf2_drives();
        self.unmounted_bootloaders = zmk_flash::uf2::scan_unmounted_bootloaders();
        self.serial_ports = list_serial_devices();
        if self.selected_touch_port.is_none()
            && let Some(first) = self.serial_ports.iter().find(|p| p.is_usb)
        {
            self.selected_touch_port = Some(first.port_name.clone());
        }
        self.last_device_poll = Instant::now();
    }

    pub fn refresh_git_status(&mut self) {
        let Some(repo) = &self.repo else { return };
        if let Ok(status) = git_status(&repo.root) {
            self.git_status = status;
        }
    }

    pub fn open_repo_dialog(&mut self, ctx: &egui::Context) {
        if self.dialog_rx.is_some() {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            if let Some(folder) = rfd::FileDialog::new()
                .set_title("Open ZMK Config Repository")
                .pick_folder()
            {
                self.open_repo(folder);
            }
            let _ = ctx;
        }
        #[cfg(not(target_os = "macos"))]
        {
            let (tx, rx) = std::sync::mpsc::channel();
            let repaint = ctx.clone();
            std::thread::spawn(move || {
                let res = rfd::FileDialog::new()
                    .set_title("Open ZMK Config Repository")
                    .pick_folder();
                let _ = tx.send(DialogResult::OpenRepo(res));
                repaint.request_repaint();
            });
            self.dialog_rx = Some(rx);
        }
    }

    pub fn open_uf2_dialog(&mut self, ctx: &egui::Context) {
        if self.dialog_rx.is_some() {
            return;
        }
        #[cfg(target_os = "macos")]
        {
            if let Some(file) = rfd::FileDialog::new()
                .set_title("Select UF2 Firmware")
                .add_filter("UF2 Firmware", &["uf2"])
                .pick_file()
            {
                self.flash_single_path = file.display().to_string();
            }
            let _ = ctx;
        }
        #[cfg(not(target_os = "macos"))]
        {
            let (tx, rx) = std::sync::mpsc::channel();
            let repaint = ctx.clone();
            std::thread::spawn(move || {
                let res = rfd::FileDialog::new()
                    .set_title("Select UF2 Firmware")
                    .add_filter("UF2 Firmware", &["uf2"])
                    .pick_file();
                let _ = tx.send(DialogResult::PickUf2(res));
                repaint.request_repaint();
            });
            self.dialog_rx = Some(rx);
        }
    }

    fn poll_workers(&mut self, ctx: &egui::Context) {
        // Non-blocking file/folder dialog result
        let mut dialog_outcome = None;
        let mut dialog_disconnected = false;
        if let Some(rx) = &self.dialog_rx {
            match rx.try_recv() {
                Ok(res) => dialog_outcome = Some(res),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => dialog_disconnected = true,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(res) = dialog_outcome {
            self.dialog_rx = None;
            match res {
                DialogResult::OpenRepo(Some(path)) => self.open_repo(path),
                DialogResult::PickUf2(Some(path)) => {
                    self.flash_single_path = path.display().to_string();
                }
                DialogResult::OpenRepo(None) | DialogResult::PickUf2(None) => {}
            }
        } else if dialog_disconnected {
            self.dialog_rx = None;
        }
        if self.dialog_rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(150));
        }

        // Build events
        let mut build_events = Vec::new();
        if let Some(rx) = &self.build_rx {
            while let Ok(ev) = rx.try_recv() {
                build_events.push(ev);
            }
        }
        let mut clear_build = false;
        for ev in build_events {
            match ev {
                BuildEvent::Status(s) => self.build_status = s,
                BuildEvent::LogLine { stream, text } => {
                    self.build_logs.push(BuildLogLine { stream, text });
                    if self.build_logs.len() > 2500 {
                        self.build_logs.drain(0..500);
                    }
                }
                BuildEvent::TargetStarted { target } => {
                    self.build_status = format!("Building {target}...");
                }
                BuildEvent::TargetFinished {
                    target, success, ..
                } => {
                    self.build_logs.push(BuildLogLine {
                        stream: LogStream::System,
                        text: format!(
                            "Target {target}: {}",
                            if success { "SUCCESS" } else { "FAILED" }
                        ),
                    });
                }
                BuildEvent::ArtifactReady(art) => {
                    self.build_artifacts.retain(|a| a.path != art.path);
                    self.build_artifacts.push(art);
                    self.rebuild_split_flash_plan();
                }
                BuildEvent::Completed { success, error, .. } => {
                    let msg = if success {
                        "Build succeeded!".into()
                    } else {
                        format!("Build failed: {}", error.unwrap_or_default())
                    };
                    self.build_status = msg.clone();
                    self.toast(msg, !success);
                    clear_build = true;
                }
            }
        }
        if clear_build {
            self.build_handle = None;
            self.build_rx = None;
        }
        if self.build_handle.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        // Flash events
        let mut flash_events = Vec::new();
        if let Some(rx) = &self.flash_rx {
            while let Ok(ev) = rx.try_recv() {
                flash_events.push(ev);
            }
        }
        let mut clear_flash = false;
        for ev in flash_events {
            match ev {
                zmk_flash::FlashEvent::Status(s) => self.flash_status = s,
                zmk_flash::FlashEvent::Progress(p) => self.flash_progress = p,
                zmk_flash::FlashEvent::Log(l) => self.flash_logs.push(l),
                zmk_flash::FlashEvent::Completed { success, message } => {
                    self.flash_status = message.clone();
                    self.toast(message, !success);
                    if success && !self.split_flash_plan.steps.is_empty() {
                        self.split_flash_plan.advance();
                    }
                    clear_flash = true;
                    self.poll_hardware_devices();
                }
            }
        }
        if clear_flash {
            self.flash_rx = None;
        }
        if self.flash_rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        // Studio events
        while let Some(ev) = self.studio_worker.try_recv() {
            match ev {
                StudioEvent::DevicesDiscovered(list) => {
                    self.studio_status = format!("Found {} device(s)", list.len());
                    self.studio_devices = list;
                }
                StudioEvent::Connected(snap) => {
                    self.studio_status = format!(
                        "Connected: {} ({})",
                        snap.device_name,
                        snap.lock_state.label()
                    );
                    self.studio_snapshot = Some(snap);
                    self.refresh_layout_and_validation();
                    self.canvas_user_transformed = false;
                    self.canvas_fit_pending_frames = 4;
                    self.toast("Connected to ZMK Studio device.", false);
                }
                StudioEvent::SnapshotUpdated(snap) => {
                    self.studio_status = format!(
                        "{} ({}{})",
                        snap.device_name,
                        snap.lock_state.label(),
                        if snap.unsaved_changes {
                            " • Unsaved"
                        } else {
                            ""
                        }
                    );
                    self.studio_snapshot = Some(snap);
                }
                StudioEvent::LockStateChanged(ls) => {
                    self.toast(format!("Studio lock state: {}", ls.label()), false);
                }
                StudioEvent::UnsavedChangesChanged(_) => {}
                StudioEvent::Status(s) => self.studio_status = s,
                StudioEvent::Error(e) => {
                    self.studio_status = format!("Error: {e}");
                    self.toast(format!("Studio: {e}"), true);
                }
                StudioEvent::Disconnected => {
                    self.studio_snapshot = None;
                    self.studio_status = "Disconnected".into();
                    self.refresh_layout_and_validation();
                    self.toast("Disconnected from Studio device.", false);
                }
            }
        }

        // Periodic UF2 drive poll when on Flash tab
        if self.active_tab == ActiveTab::Flash
            && self.last_device_poll.elapsed() > Duration::from_secs(2)
        {
            self.poll_hardware_devices();
            ctx.request_repaint_after(Duration::from_secs(2));
        }

        // Expire old toasts
        let now = Instant::now();
        self.toasts.retain(|t| t.expires_at > now);
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.capture_next_key {
            if let Some(code) = views::inspector::capture_egui_key(ctx) {
                self.capture_next_key = false;
                if code != "__ESC_CANCEL__" {
                    self.apply_binding_to_selected(Binding::kp(&code));
                    self.toast(format!("Bound key to &kp {code}"), false);
                }
            }
            return;
        }

        let save = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
        let undo = KeyboardShortcut::new(Modifiers::COMMAND, Key::Z);
        let redo = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);

        if ctx.input_mut(|i| i.consume_shortcut(&save)) {
            self.save_repo();
        } else if ctx.input_mut(|i| i.consume_shortcut(&redo)) {
            self.perform_redo();
        } else if ctx.input_mut(|i| i.consume_shortcut(&undo)) {
            self.perform_undo();
        }
    }
}

impl eframe::App for ZmkForgeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_workers(&ctx);
        self.handle_shortcuts(&ctx);

        views::top_bar::show(self, ui);
        views::sidebar::show(self, ui);

        if self.active_tab == ActiveTab::Keymap {
            views::inspector::show(self, ui);
        }

        egui::CentralPanel::default().show(ui, |ui| match self.active_tab {
            ActiveTab::Keymap => {
                if self.show_split_raw_dts {
                    let avail_h = ui.available_height();
                    ui.allocate_ui(egui::vec2(ui.available_width(), avail_h * 0.62), |ui| {
                        views::canvas::show(self, ui);
                    });
                    ui.separator();
                    views::raw_editor::show(self, ui, true);
                } else {
                    views::canvas::show(self, ui);
                }
            }
            ActiveTab::Combos => views::combos::show(self, ui),
            ActiveTab::Macros => views::macros::show(self, ui),
            ActiveTab::Behaviors => views::behaviors::show(self, ui),
            ActiveTab::Kconfig => views::kconfig::show(self, ui),
            ActiveTab::Build => views::build_panel::show(self, ui),
            ActiveTab::Flash => views::flash_panel::show(self, ui),
            ActiveTab::Studio => views::studio_panel::show(self, ui),
            ActiveTab::Git => views::git_panel::show(self, ui),
            ActiveTab::RawDts => views::raw_editor::show(self, ui, false),
        });

        // Diagnostics popup window
        if self.show_diagnostics_window {
            let mut open = self.show_diagnostics_window;
            egui::Window::new("Validation Diagnostics")
                .open(&mut open)
                .default_size([560.0, 320.0])
                .show(&ctx, |ui| {
                    if self.diagnostics.is_empty() {
                        ui.label("No issues detected. Your ZMK config looks great!");
                    } else {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            let pal = crate::theme::AppPalette::for_kind(self.theme);
                            for d in &self.diagnostics {
                                let (tag, color) = match d.severity {
                                    zmk_core::DiagnosticSeverity::Error => ("ERROR", pal.error),
                                    zmk_core::DiagnosticSeverity::Warning => ("WARN", pal.warning),
                                    zmk_core::DiagnosticSeverity::Info => ("INFO", pal.accent),
                                };
                                ui.horizontal_wrapped(|ui| {
                                    ui.colored_label(color, format!("[{tag}]"));
                                    ui.strong(&d.location);
                                    ui.label(&d.message);
                                });
                                ui.separator();
                            }
                        });
                    }
                });
            self.show_diagnostics_window = open;
        }

        // Rename layer popup
        if let Some((idx, mut draft)) = self.rename_layer_draft.take() {
            let mut keep = true;
            let mut confirm = false;
            egui::Window::new(format!("Rename Layer #{idx}"))
                .collapsible(false)
                .resizable(false)
                .show(&ctx, |ui| {
                    ui.text_edit_singleline(&mut draft);
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() {
                            confirm = true;
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                });
            if confirm {
                let snap = self.snapshot_history(format!("Rename layer #{idx}"));
                let mut ok = false;
                if let Some(repo) = &mut self.repo
                    && let Some(doc) = &mut repo.keymap
                    && doc.rename_layer(idx, &draft).is_ok()
                {
                    repo.keymap_dirty = true;
                    self.raw_keymap_draft = doc.source.clone();
                    ok = true;
                }
                if ok {
                    self.undo.push(snap);
                    self.refresh_layout_and_validation();
                }
            } else if keep {
                self.rename_layer_draft = Some((idx, draft));
            }
        }

        // Floating toast notifications
        if !self.toasts.is_empty() {
            let pal = crate::theme::AppPalette::for_kind(self.theme);
            egui::Area::new(egui::Id::unique("zmk_forge_toasts"))
                .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16.0, -16.0))
                .show(&ctx, |ui| {
                    for toast in self.toasts.iter().rev().take(4) {
                        let color = if toast.is_error {
                            pal.error
                        } else {
                            pal.success
                        };
                        egui::Frame::popup(ui.style())
                            .stroke(egui::Stroke::new(1.0, color))
                            .show(ui, |ui| {
                                ui.colored_label(color, &toast.message);
                            });
                    }
                });
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        let prefs = PersistedPrefs {
            last_repo: self.last_repo.clone(),
            recent_repos: self.recent_repos.clone(),
            theme: Some(self.theme),
        };
        if let Ok(json) = serde_json::to_string(&prefs) {
            storage.set_string(PERSIST_KEY, json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_repos_deduplicates_orders_and_caps() {
        let mut list = Vec::new();
        for i in 0..12 {
            record_recent_repo(&mut list, PathBuf::from(format!("/repo/{i}")));
        }
        assert_eq!(list.len(), MAX_RECENT_REPOS);
        assert_eq!(list[0], PathBuf::from("/repo/11"));
        assert_eq!(list[9], PathBuf::from("/repo/2"));

        // Re-adding existing item moves it to front without duplicating
        record_recent_repo(&mut list, PathBuf::from("/repo/5"));
        assert_eq!(list.len(), MAX_RECENT_REPOS);
        assert_eq!(list[0], PathBuf::from("/repo/5"));
        assert_eq!(
            list.iter()
                .filter(|p| p.as_path() == std::path::Path::new("/repo/5"))
                .count(),
            1
        );
    }

    #[test]
    fn resolve_fixture_path_finds_bundled_fixture() {
        let p = resolve_fixture_path("corne-split");
        assert!(p.ends_with("fixtures/corne-split"));
    }
}
