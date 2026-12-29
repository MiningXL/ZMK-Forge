//! Multi-source physical keyboard layout resolver:
//! 1. Active ZMK Studio device layout (when connected)
//! 2. Local repo `.dtsi` (`zmk,physical-layout`)
//! 3. Local repo `info.json`
//! 4. Built-in presets (Corne, Sofle, Lily58, Sweep, Kyria, Planck, 60% ANSI)
//! 5. Adjustable grid fallback

pub mod dtsi;
pub mod grid;
pub mod info_json;
pub mod presets;

use serde::{Deserialize, Serialize};

use crate::workspace::ZmkRepo;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SplitHalf {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyGeometry {
    pub index: usize,
    /// X position in standard key units (1.0 = 1U).
    pub x: f32,
    /// Y position in standard key units.
    pub y: f32,
    /// Key width in key units.
    pub w: f32,
    /// Key height in key units.
    pub h: f32,
    /// Clockwise rotation angle in degrees.
    pub r_deg: f32,
    /// Rotation pivot X coordinate in key units.
    pub rx: f32,
    /// Rotation pivot Y coordinate in key units.
    pub ry: f32,
    /// Optional split-half hint.
    pub half: Option<SplitHalf>,
}

impl KeyGeometry {
    pub fn simple(index: usize, x: f32, y: f32) -> Self {
        Self {
            index,
            x,
            y,
            w: 1.0,
            h: 1.0,
            r_deg: 0.0,
            rx: x,
            ry: y,
            half: None,
        }
    }

    /// Computes the 4 rotated corner points `(x, y)` in key units.
    pub fn corners(&self) -> [(f32, f32); 4] {
        let local = [
            (self.x, self.y),
            (self.x + self.w, self.y),
            (self.x + self.w, self.y + self.h),
            (self.x, self.y + self.h),
        ];
        if self.r_deg.abs() < 0.001 {
            return local;
        }
        let rad = self.r_deg.to_radians();
        let (sin, cos) = rad.sin_cos();
        local.map(|(px, py)| {
            let dx = px - self.rx;
            let dy = py - self.ry;
            (self.rx + dx * cos - dy * sin, self.ry + dx * sin + dy * cos)
        })
    }

    /// Returns center point `(cx, cy)` in key units after rotation.
    pub fn center(&self) -> (f32, f32) {
        let cx = self.x + self.w * 0.5;
        let cy = self.y + self.h * 0.5;
        if self.r_deg.abs() < 0.001 {
            return (cx, cy);
        }
        let rad = self.r_deg.to_radians();
        let (sin, cos) = rad.sin_cos();
        let dx = cx - self.rx;
        let dy = cy - self.ry;
        (self.rx + dx * cos - dy * sin, self.ry + dx * sin + dy * cos)
    }

    /// Exact hit test transforming `(px, py)` into unrotated key-local space.
    pub fn contains_point(&self, px: f32, py: f32) -> bool {
        let (lx, ly) = if self.r_deg.abs() < 0.001 {
            (px, py)
        } else {
            let rad = (-self.r_deg).to_radians();
            let (sin, cos) = rad.sin_cos();
            let dx = px - self.rx;
            let dy = py - self.ry;
            (self.rx + dx * cos - dy * sin, self.ry + dx * sin + dy * cos)
        };
        lx >= self.x && lx <= self.x + self.w && ly >= self.y && ly <= self.y + self.h
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayoutSource {
    ZmkStudio,
    LocalDtsi(String),
    InfoJson(String),
    BuiltInPreset(String),
    GridFallback,
}

impl LayoutSource {
    pub fn display_label(&self) -> String {
        match self {
            Self::ZmkStudio => "ZMK Studio (Live)".to_string(),
            Self::LocalDtsi(file) => format!("DTSI ({file})"),
            Self::InfoJson(file) => format!("info.json ({file})"),
            Self::BuiltInPreset(name) => format!("Preset ({name})"),
            Self::GridFallback => "Grid Fallback".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysicalLayout {
    pub name: String,
    pub source: LayoutSource,
    pub keys: Vec<KeyGeometry>,
}

impl PhysicalLayout {
    /// Computes axis-aligned bounding box `(min_x, min_y, max_x, max_y)` in key units.
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for key in &self.keys {
            for (cx, cy) in key.corners() {
                min_x = min_x.min(cx);
                min_y = min_y.min(cy);
                max_x = max_x.max(cx);
                max_y = max_y.max(cy);
            }
        }
        if !min_x.is_finite() {
            (0.0, 0.0, 1.0, 1.0)
        } else {
            (min_x, min_y, max_x, max_y)
        }
    }
}

/// Resolves the best physical layout using the 5-tier priority chain.
pub fn resolve_layout(
    studio_layout: Option<&PhysicalLayout>,
    repo: Option<&ZmkRepo>,
    key_count: usize,
    forced_preset: Option<&str>,
    grid_cols: usize,
    grid_split_gap: bool,
) -> PhysicalLayout {
    if let Some(preset_id) = forced_preset
        && let Some(layout) = presets::preset_by_id(preset_id)
    {
        return layout;
    }

    if let Some(live) = studio_layout {
        return live.clone();
    }

    if let Some(r) = repo {
        // 2. Local DTSI `zmk,physical-layout`
        for dtsi_file in &r.dtsi_files {
            if let Some(layout) = dtsi::parse_physical_layout_dtsi(
                &dtsi_file.content,
                &dtsi_file
                    .path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("layout.dtsi")
                    .to_string(),
            ) {
                return layout;
            }
        }

        // 3. Local `info.json`
        if let Some((path, content)) = &r.info_json {
            let fname = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("info.json");
            if let Some(layout) = info_json::parse_info_json(content, fname) {
                return layout;
            }
        }

        // 4. Built-in preset matched against build.yaml shields/boards & key count
        let hints = r.layout_hints();
        if let Some(layout) = presets::match_preset(&hints, key_count) {
            return layout;
        }
    } else if let Some(layout) = presets::match_preset(&[], key_count) {
        return layout;
    }

    // 5. Grid fallback
    let count = key_count.max(1);
    grid::generate_grid(count, grid_cols.max(1), grid_split_gap)
}
