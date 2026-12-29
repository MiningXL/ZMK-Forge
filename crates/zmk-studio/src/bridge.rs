//! Bidirectional bridge between ZMK Studio protobuf types and `zmk-core` models.

use zmk_core::dts::PatchError;
use zmk_core::dts::model::{Binding, KeymapDoc};
use zmk_core::keycodes::{hid_encoded_to_keycode, keycode_to_hid_encoded};
use zmk_core::layout::{KeyGeometry, LayoutSource, PhysicalLayout};
use zmk_studio_api::proto::zmk::keymap::{BehaviorBinding, PhysicalLayout as ProtoPhysicalLayout};

use crate::{StudioBehaviorMeta, StudioBinding, StudioSnapshot};

/// Converts a ZMK Studio protobuf `PhysicalLayout` (centi-units & centi-degrees clockwise)
/// into `zmk_core::layout::PhysicalLayout`.
pub fn proto_layout_to_core(proto: &ProtoPhysicalLayout) -> PhysicalLayout {
    let keys = proto
        .keys
        .iter()
        .enumerate()
        .map(|(index, k)| KeyGeometry {
            index,
            x: k.x as f32 / 100.0,
            y: k.y as f32 / 100.0,
            w: (k.width as f32 / 100.0).max(0.25),
            h: (k.height as f32 / 100.0).max(0.25),
            r_deg: k.r as f32 / 100.0,
            rx: k.rx as f32 / 100.0,
            ry: k.ry as f32 / 100.0,
            half: None,
        })
        .collect();
    PhysicalLayout {
        name: if proto.name.is_empty() {
            "Studio Layout".to_string()
        } else {
            proto.name.clone()
        },
        source: LayoutSource::ZmkStudio,
        keys,
    }
}

/// Formats a Studio `BehaviorBinding` into a human-friendly DTS string using behavior metadata.
pub fn studio_binding_to_dts(
    binding: &BehaviorBinding,
    behaviors: &[StudioBehaviorMeta],
) -> String {
    let beh_name = behaviors
        .iter()
        .find(|b| b.id as i32 == binding.behavior_id)
        .map(|b| normalize_behavior_name(&b.display_name))
        .unwrap_or("kp");

    match beh_name {
        "kp" => {
            let key = hid_encoded_to_keycode(binding.param1).unwrap_or_else(|| "A".to_string());
            format!("&kp {key}")
        }
        "mt" => {
            let mod_key =
                hid_encoded_to_keycode(binding.param1).unwrap_or_else(|| "LSHFT".to_string());
            let tap = hid_encoded_to_keycode(binding.param2).unwrap_or_else(|| "A".to_string());
            format!("&mt {mod_key} {tap}")
        }
        "lt" => {
            let tap = hid_encoded_to_keycode(binding.param2).unwrap_or_else(|| "SPACE".to_string());
            format!("&lt {} {tap}", binding.param1)
        }
        "mo" | "to" | "tog" | "sl" => format!("&{beh_name} {}", binding.param1),
        "trans" => "&trans".to_string(),
        "none" => "&none".to_string(),
        "caps_word" => "&caps_word".to_string(),
        "bootloader" => "&bootloader".to_string(),
        "sys_reset" => "&sys_reset".to_string(),
        "studio_unlock" => "&studio_unlock".to_string(),
        other => {
            if binding.param1 == 0 && binding.param2 == 0 {
                format!("&{other}")
            } else if binding.param2 == 0 {
                format!("&{other} {}", binding.param1)
            } else {
                format!("&{other} {} {}", binding.param1, binding.param2)
            }
        }
    }
}

/// Converts a DTS binding string (e.g. `"&kp A"`, `"&mo 1"`, `"&trans"`) into a Studio
/// `BehaviorBinding` using the connected device's behavior catalog.
pub fn dts_to_studio_binding(
    dts: &str,
    behaviors: &[StudioBehaviorMeta],
) -> Option<BehaviorBinding> {
    let parsed = Binding::from_raw(dts);
    let target = parsed.behavior.as_str();
    let beh = behaviors
        .iter()
        .find(|b| normalize_behavior_name(&b.display_name) == target)?;

    let (param1, param2) = match target {
        "kp" => {
            let code = parsed.params.first().map(String::as_str).unwrap_or("A");
            (keycode_to_hid_encoded(code).unwrap_or(0x0007_0004), 0)
        }
        "mt" => {
            let m = parsed.params.first().map(String::as_str).unwrap_or("LSHFT");
            let t = parsed.params.get(1).map(String::as_str).unwrap_or("A");
            (
                keycode_to_hid_encoded(m).unwrap_or(0x0007_00E1),
                keycode_to_hid_encoded(t).unwrap_or(0x0007_0004),
            )
        }
        "lt" => {
            let layer = parsed
                .params
                .first()
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(0);
            let tap = parsed.params.get(1).map(String::as_str).unwrap_or("SPACE");
            (layer, keycode_to_hid_encoded(tap).unwrap_or(0x0007_002C))
        }
        "mo" | "to" | "tog" | "sl" => {
            let layer = parsed
                .params
                .first()
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(0);
            (layer, 0)
        }
        _ => {
            let p1 = parsed
                .params
                .first()
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(0);
            let p2 = parsed
                .params
                .get(1)
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(0);
            (p1, p2)
        }
    };

    Some(BehaviorBinding {
        behavior_id: beh.id as i32,
        param1,
        param2,
    })
}

/// Losslessly exports modified bindings from a live `StudioSnapshot` into an open `KeymapDoc`.
/// Returns the number of changed bindings patched into the `.keymap` file.
pub fn export_studio_to_keymap(
    snapshot: &StudioSnapshot,
    doc: &mut KeymapDoc,
) -> Result<usize, PatchError> {
    let mut total_changed = 0usize;
    let layer_count = snapshot.layers.len().min(doc.layers.len());

    for l_idx in 0..layer_count {
        let s_layer = &snapshot.layers[l_idx];
        let mut updates = Vec::new();
        let key_count = s_layer.bindings.len().min(doc.layers[l_idx].bindings.len());
        for k_idx in 0..key_count {
            let sb: &StudioBinding = &s_layer.bindings[k_idx];
            let incoming = Binding::from_raw(&sb.display_dts);
            let existing = &doc.layers[l_idx].bindings[k_idx];
            if incoming.to_dts() != existing.to_dts() {
                updates.push((k_idx, incoming));
            }
        }
        if !updates.is_empty() {
            total_changed += updates.len();
            doc.set_bindings_batch(l_idx, &updates)?;
        }
    }

    Ok(total_changed)
}

pub fn normalize_behavior_name(display_name: &str) -> &str {
    let lower = display_name.trim().to_ascii_lowercase();
    if lower.contains("key press") || lower == "kp" {
        "kp"
    } else if lower.contains("mod-tap") || lower == "mt" {
        "mt"
    } else if lower.contains("layer-tap") || lower == "lt" {
        "lt"
    } else if lower.contains("momentary") || lower == "mo" {
        "mo"
    } else if lower.contains("toggle") || lower == "tog" {
        "tog"
    } else if lower.contains("to layer") || lower == "to" {
        "to"
    } else if lower.contains("sticky layer") || lower == "sl" {
        "sl"
    } else if lower.contains("sticky key") || lower == "sk" {
        "sk"
    } else if lower.contains("transparent") || lower == "trans" {
        "trans"
    } else if lower.contains("none") {
        "none"
    } else if lower.contains("caps word") || lower == "caps_word" {
        "caps_word"
    } else if lower.contains("bootloader") {
        "bootloader"
    } else if lower.contains("reset") || lower == "sys_reset" {
        "sys_reset"
    } else if lower.contains("unlock") || lower == "studio_unlock" {
        "studio_unlock"
    } else if lower.contains("bluetooth") || lower == "bt" {
        "bt"
    } else {
        "kp"
    }
}
