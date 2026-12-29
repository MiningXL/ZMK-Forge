//! Parser for standard QMK/ZMK `info.json` layout definitions.

use serde::Deserialize;
use std::collections::BTreeMap;

use crate::layout::{KeyGeometry, LayoutSource, PhysicalLayout};

#[derive(Debug, Deserialize)]
struct InfoJson {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    layouts: BTreeMap<String, InfoLayout>,
}

#[derive(Debug, Deserialize)]
struct InfoLayout {
    #[serde(default)]
    layout: Vec<InfoKey>,
}

#[derive(Debug, Deserialize)]
struct InfoKey {
    x: f32,
    y: f32,
    #[serde(default = "one")]
    w: f32,
    #[serde(default = "one")]
    h: f32,
    #[serde(default)]
    r: f32,
    #[serde(default)]
    rx: Option<f32>,
    #[serde(default)]
    ry: Option<f32>,
}

fn one() -> f32 {
    1.0
}

pub fn parse_info_json(source: &str, file_label: &str) -> Option<PhysicalLayout> {
    let parsed: InfoJson = serde_json::from_str(source).ok()?;
    let (layout_key, layout_data) = parsed
        .layouts
        .into_iter()
        .find(|(_, v)| !v.layout.is_empty())?;
    let keys = layout_data
        .layout
        .into_iter()
        .enumerate()
        .map(|(index, k)| KeyGeometry {
            index,
            x: k.x,
            y: k.y,
            w: k.w,
            h: k.h,
            r_deg: k.r,
            rx: k.rx.unwrap_or(k.x),
            ry: k.ry.unwrap_or(k.y),
            half: None,
        })
        .collect();
    Some(PhysicalLayout {
        name: parsed.name.unwrap_or(layout_key),
        source: LayoutSource::InfoJson(file_label.to_string()),
        keys,
    })
}
