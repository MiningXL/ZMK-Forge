//! Accurate built-in physical layout presets for popular ZMK keyboards.

use crate::layout::{KeyGeometry, LayoutSource, PhysicalLayout, SplitHalf};

pub const PRESET_LIST: &[(&str, &str)] = &[
    ("corne42", "Corne 42 (3x6+3 Split)"),
    ("corne36", "Corne 36 (3x5+3 Split)"),
    ("sweep34", "Ferris Sweep 34 (3x5+2 Split)"),
    ("lily58", "Lily58 (4x6+4+1 Split)"),
    ("sofle58", "Sofle 58 (4x6+5 Split)"),
    ("kyria50", "Kyria 50 (3x6+5 Split)"),
    ("planck48", "Planck 48 (4x12 Ortho)"),
    ("ansi60", "60% ANSI (61-key)"),
];

pub fn preset_by_id(id: &str) -> Option<PhysicalLayout> {
    match id {
        "corne42" => Some(corne_42()),
        "corne36" => Some(corne_36()),
        "sweep34" => Some(sweep_34()),
        "lily58" => Some(lily58()),
        "sofle58" => Some(sofle_58()),
        "kyria50" => Some(kyria_50()),
        "planck48" => Some(planck_48()),
        "ansi60" => Some(ansi_60()),
        _ => None,
    }
}

/// Attempts to match a built-in preset using shield/board hints from `build.yaml` and key count.
pub fn match_preset(hints: &[String], key_count: usize) -> Option<PhysicalLayout> {
    let joined = hints.join(" ").to_lowercase();

    if joined.contains("corne") || joined.contains("crkbd") {
        return Some(if key_count == 36 {
            corne_36()
        } else {
            corne_42()
        });
    }
    if joined.contains("sweep") || joined.contains("ferris") {
        return Some(sweep_34());
    }
    if joined.contains("lily58") {
        return Some(lily58());
    }
    if joined.contains("sofle") {
        return Some(sofle_58());
    }
    if joined.contains("kyria") {
        return Some(kyria_50());
    }
    if joined.contains("planck") {
        return Some(planck_48());
    }
    if joined.contains("bt60") || joined.contains("ansi") {
        return Some(ansi_60());
    }

    // Fallback match by exact key count when unambiguous
    match key_count {
        42 => Some(corne_42()),
        36 => Some(corne_36()),
        34 => Some(sweep_34()),
        50 => Some(kyria_50()),
        48 => Some(planck_48()),
        61 => Some(ansi_60()),
        _ => None,
    }
}

fn split_col_stagger_rows(
    cols_per_half: usize,
    rows: usize,
    stagger_left: &[f32],
    gap: f32,
) -> (Vec<KeyGeometry>, Vec<KeyGeometry>) {
    let mut left_grid = Vec::new();
    let mut right_grid = Vec::new();
    let half_width = cols_per_half as f32;

    for r in 0..rows {
        for c in 0..cols_per_half {
            let y = r as f32 + stagger_left.get(c).copied().unwrap_or(0.0);
            let x = c as f32;
            left_grid.push(KeyGeometry {
                index: 0,
                x,
                y,
                w: 1.0,
                h: 1.0,
                r_deg: 0.0,
                rx: x,
                ry: y,
                half: Some(SplitHalf::Left),
            });
        }
        for c in 0..cols_per_half {
            let mir = cols_per_half - 1 - c;
            let y = r as f32 + stagger_left.get(mir).copied().unwrap_or(0.0);
            let x = half_width + gap + c as f32;
            right_grid.push(KeyGeometry {
                index: 0,
                x,
                y,
                w: 1.0,
                h: 1.0,
                r_deg: 0.0,
                rx: x,
                ry: y,
                half: Some(SplitHalf::Right),
            });
        }
    }
    (left_grid, right_grid)
}

fn reindex(mut keys: Vec<KeyGeometry>) -> Vec<KeyGeometry> {
    for (i, k) in keys.iter_mut().enumerate() {
        k.index = i;
    }
    keys
}

/// Appends left thumb keys and their exact mirrored right counterparts pivoted around each key center.
fn push_mirrored_thumbs(
    keys: &mut Vec<KeyGeometry>,
    cols_per_half: usize,
    gap: f32,
    left_thumbs: &[(f32, f32, f32, f32, f32)],
) {
    let center_x = cols_per_half as f32 + gap * 0.5;
    for &(x, y, w, h, r_deg) in left_thumbs {
        keys.push(KeyGeometry {
            index: 0,
            x,
            y,
            w,
            h,
            r_deg,
            rx: x + w * 0.5,
            ry: y + h * 0.5,
            half: Some(SplitHalf::Left),
        });
    }
    for &(x, y, w, h, r_deg) in left_thumbs.iter().rev() {
        let mx = 2.0 * center_x - (x + w);
        keys.push(KeyGeometry {
            index: 0,
            x: mx,
            y,
            w,
            h,
            r_deg: -r_deg,
            rx: mx + w * 0.5,
            ry: y + h * 0.5,
            half: Some(SplitHalf::Right),
        });
    }
}

/// Corne 42-key (3x6+3) split layout with rotated thumb clusters matching standard crkbd geometry.
pub fn corne_42() -> PhysicalLayout {
    let stagger = [0.35, 0.35, 0.15, 0.0, 0.15, 0.25];
    let gap = 3.2;
    let (left, right) = split_col_stagger_rows(6, 3, &stagger, gap);
    let mut keys = Vec::with_capacity(42);
    for r in 0..3 {
        keys.extend_from_slice(&left[r * 6..(r + 1) * 6]);
        keys.extend_from_slice(&right[r * 6..(r + 1) * 6]);
    }
    push_mirrored_thumbs(
        &mut keys,
        6,
        gap,
        &[
            (3.50, 3.35, 1.0, 1.0, 0.0),
            (4.68, 3.48, 1.0, 1.0, 12.0),
            (5.92, 3.74, 1.0, 1.5, 24.0),
        ],
    );

    PhysicalLayout {
        name: "Corne 42".to_string(),
        source: LayoutSource::BuiltInPreset("Corne 42".to_string()),
        keys: reindex(keys),
    }
}

/// Corne 36-key (3x5+3) split layout.
pub fn corne_36() -> PhysicalLayout {
    let stagger = [0.35, 0.15, 0.0, 0.15, 0.25];
    let gap = 3.2;
    let (left, right) = split_col_stagger_rows(5, 3, &stagger, gap);
    let mut keys = Vec::with_capacity(36);
    for r in 0..3 {
        keys.extend_from_slice(&left[r * 5..(r + 1) * 5]);
        keys.extend_from_slice(&right[r * 5..(r + 1) * 5]);
    }
    push_mirrored_thumbs(
        &mut keys,
        5,
        gap,
        &[
            (2.50, 3.35, 1.0, 1.0, 0.0),
            (3.68, 3.48, 1.0, 1.0, 12.0),
            (4.92, 3.74, 1.0, 1.5, 24.0),
        ],
    );

    PhysicalLayout {
        name: "Corne 36".to_string(),
        source: LayoutSource::BuiltInPreset("Corne 36".to_string()),
        keys: reindex(keys),
    }
}

/// Ferris Sweep 34-key (3x5+2) split layout.
pub fn sweep_34() -> PhysicalLayout {
    let stagger = [0.6, 0.35, 0.0, 0.15, 0.3];
    let gap = 3.0;
    let (left, right) = split_col_stagger_rows(5, 3, &stagger, gap);
    let mut keys = Vec::with_capacity(34);
    for r in 0..3 {
        keys.extend_from_slice(&left[r * 5..(r + 1) * 5]);
        keys.extend_from_slice(&right[r * 5..(r + 1) * 5]);
    }
    push_mirrored_thumbs(
        &mut keys,
        5,
        gap,
        &[(3.65, 3.55, 1.0, 1.0, 12.0), (4.85, 3.85, 1.0, 1.0, 24.0)],
    );

    PhysicalLayout {
        name: "Sweep 34".to_string(),
        source: LayoutSource::BuiltInPreset("Sweep 34".to_string()),
        keys: reindex(keys),
    }
}

/// Lily58 58-key split layout.
pub fn lily58() -> PhysicalLayout {
    let stagger = [0.4, 0.4, 0.15, 0.0, 0.15, 0.3];
    let gap = 3.6;
    let center_x = 6.0 + gap * 0.5;
    let (left, right) = split_col_stagger_rows(6, 4, &stagger, gap);
    let mut keys = Vec::with_capacity(58);
    for r in 0..3 {
        keys.extend_from_slice(&left[r * 6..(r + 1) * 6]);
        keys.extend_from_slice(&right[r * 6..(r + 1) * 6]);
    }
    keys.extend_from_slice(&left[18..24]);
    keys.push(KeyGeometry {
        index: 0,
        x: 6.15,
        y: 3.30,
        w: 1.0,
        h: 1.0,
        r_deg: 0.0,
        rx: 6.65,
        ry: 3.80,
        half: Some(SplitHalf::Left),
    });
    let extra_rx = 2.0 * center_x - 7.15;
    keys.push(KeyGeometry {
        index: 0,
        x: extra_rx,
        y: 3.30,
        w: 1.0,
        h: 1.0,
        r_deg: 0.0,
        rx: extra_rx + 0.5,
        ry: 3.80,
        half: Some(SplitHalf::Right),
    });
    keys.extend_from_slice(&right[18..24]);
    push_mirrored_thumbs(
        &mut keys,
        6,
        gap,
        &[
            (2.40, 4.55, 1.0, 1.0, 0.0),
            (3.50, 4.55, 1.0, 1.0, 0.0),
            (4.60, 4.55, 1.0, 1.0, 0.0),
            (5.90, 4.65, 1.0, 1.5, 20.0),
        ],
    );

    PhysicalLayout {
        name: "Lily58".to_string(),
        source: LayoutSource::BuiltInPreset("Lily58".to_string()),
        keys: reindex(keys),
    }
}

/// Sofle 58-key split layout.
pub fn sofle_58() -> PhysicalLayout {
    let mut layout = lily58();
    layout.name = "Sofle 58".to_string();
    layout.source = LayoutSource::BuiltInPreset("Sofle 58".to_string());
    layout
}

/// Kyria 50-key split layout.
pub fn kyria_50() -> PhysicalLayout {
    let stagger = [0.65, 0.55, 0.25, 0.0, 0.2, 0.35];
    let gap = 4.0;
    let (left, right) = split_col_stagger_rows(6, 3, &stagger, gap);
    let mut keys = Vec::with_capacity(50);
    for r in 0..3 {
        keys.extend_from_slice(&left[r * 6..(r + 1) * 6]);
        keys.extend_from_slice(&right[r * 6..(r + 1) * 6]);
    }
    push_mirrored_thumbs(
        &mut keys,
        6,
        gap,
        &[
            (1.60, 3.80, 1.0, 1.0, 0.0),
            (2.65, 3.70, 1.0, 1.0, 0.0),
            (3.70, 3.65, 1.0, 1.0, 0.0),
            (4.88, 3.74, 1.0, 1.0, 10.0),
            (6.05, 4.02, 1.0, 1.0, 20.0),
            (4.68, 4.86, 1.0, 1.0, 10.0),
            (5.85, 5.14, 1.0, 1.0, 20.0),
        ],
    );

    PhysicalLayout {
        name: "Kyria 50".to_string(),
        source: LayoutSource::BuiltInPreset("Kyria 50".to_string()),
        keys: reindex(keys),
    }
}

/// Planck 48-key (4x12) ortholinear layout.
pub fn planck_48() -> PhysicalLayout {
    let mut keys = Vec::with_capacity(48);
    for r in 0..4 {
        for c in 0..12 {
            keys.push(KeyGeometry::simple(r * 12 + c, c as f32, r as f32));
        }
    }
    PhysicalLayout {
        name: "Planck 48".to_string(),
        source: LayoutSource::BuiltInPreset("Planck 48".to_string()),
        keys,
    }
}

/// Standard 61-key 60% ANSI layout.
pub fn ansi_60() -> PhysicalLayout {
    let rows: &[&[(f32, f32)]] = &[
        &[
            (0.0, 1.0),
            (1.0, 1.0),
            (2.0, 1.0),
            (3.0, 1.0),
            (4.0, 1.0),
            (5.0, 1.0),
            (6.0, 1.0),
            (7.0, 1.0),
            (8.0, 1.0),
            (9.0, 1.0),
            (10.0, 1.0),
            (11.0, 1.0),
            (12.0, 1.0),
            (13.0, 2.0),
        ],
        &[
            (0.0, 1.5),
            (1.5, 1.0),
            (2.5, 1.0),
            (3.5, 1.0),
            (4.5, 1.0),
            (5.5, 1.0),
            (6.5, 1.0),
            (7.5, 1.0),
            (8.5, 1.0),
            (9.5, 1.0),
            (10.5, 1.0),
            (11.5, 1.0),
            (12.5, 1.0),
            (13.5, 1.5),
        ],
        &[
            (0.0, 1.75),
            (1.75, 1.0),
            (2.75, 1.0),
            (3.75, 1.0),
            (4.75, 1.0),
            (5.75, 1.0),
            (6.75, 1.0),
            (7.75, 1.0),
            (8.75, 1.0),
            (9.75, 1.0),
            (10.75, 1.0),
            (11.75, 1.0),
            (12.75, 2.25),
        ],
        &[
            (0.0, 2.25),
            (2.25, 1.0),
            (3.25, 1.0),
            (4.25, 1.0),
            (5.25, 1.0),
            (6.25, 1.0),
            (7.25, 1.0),
            (8.25, 1.0),
            (9.25, 1.0),
            (10.25, 1.0),
            (11.25, 1.0),
            (12.25, 2.75),
        ],
        &[
            (0.0, 1.25),
            (1.25, 1.25),
            (2.5, 1.25),
            (3.75, 6.25),
            (10.0, 1.25),
            (11.25, 1.25),
            (12.5, 1.25),
            (13.75, 1.25),
        ],
    ];
    let mut keys = Vec::with_capacity(61);
    for (r, row) in rows.iter().enumerate() {
        for &(x, w) in *row {
            keys.push(KeyGeometry {
                index: keys.len(),
                x,
                y: r as f32,
                w,
                h: 1.0,
                r_deg: 0.0,
                rx: x,
                ry: r as f32,
                half: None,
            });
        }
    }
    PhysicalLayout {
        name: "60% ANSI".to_string(),
        source: LayoutSource::BuiltInPreset("60% ANSI".to_string()),
        keys,
    }
}
