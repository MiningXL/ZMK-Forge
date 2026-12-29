//! Adjustable grid fallback layout when no DTSI, `info.json`, or preset matches.

use crate::layout::{KeyGeometry, LayoutSource, PhysicalLayout, SplitHalf};

pub fn generate_grid(key_count: usize, cols: usize, split_gap: bool) -> PhysicalLayout {
    let cols = cols.max(1);
    let mid = cols / 2;
    let gap = if split_gap && cols >= 4 { 1.5 } else { 0.0 };

    let keys = (0..key_count)
        .map(|i| {
            let r = i / cols;
            let c = i % cols;
            let is_right = split_gap && cols >= 4 && c >= mid;
            let x = c as f32 + if is_right { gap } else { 0.0 };
            let y = r as f32;
            KeyGeometry {
                index: i,
                x,
                y,
                w: 1.0,
                h: 1.0,
                r_deg: 0.0,
                rx: x,
                ry: y,
                half: if split_gap && cols >= 4 {
                    Some(if is_right {
                        SplitHalf::Right
                    } else {
                        SplitHalf::Left
                    })
                } else {
                    None
                },
            }
        })
        .collect();

    PhysicalLayout {
        name: format!("Grid ({key_count} keys, {cols} cols)"),
        source: LayoutSource::GridFallback,
        keys,
    }
}
