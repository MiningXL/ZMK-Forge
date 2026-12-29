//! Parser for ZMK `zmk,physical-layout` `.dtsi` files using `&key_physical_attrs`.

use crate::dts::lexer::TokenKind;
use crate::dts::parser::{DtsNode, parse_dts_nodes, parse_int};
use crate::layout::{KeyGeometry, LayoutSource, PhysicalLayout};

/// Extracts the first `zmk,physical-layout` node containing `&key_physical_attrs` entries.
pub fn parse_physical_layout_dtsi(source: &str, file_label: &str) -> Option<PhysicalLayout> {
    let (nodes, _) = parse_dts_nodes(source);
    let mut found = None;
    for node in &nodes {
        if let Some(layout) = find_physical_layout(node, file_label) {
            found = Some(layout);
            break;
        }
    }
    found
}

fn find_physical_layout(node: &DtsNode, file_label: &str) -> Option<PhysicalLayout> {
    if node.compatible().as_deref() == Some("zmk,physical-layout")
        && let Some(keys_prop) = node.prop("keys")
    {
        let mut keys = Vec::new();
        let mut in_angle = false;
        let mut nums: Vec<i64> = Vec::new();
        let mut collecting = false;

        for tok in &keys_prop.tokens {
            match &tok.kind {
                TokenKind::LAngle => in_angle = true,
                TokenKind::RAngle => {
                    if collecting && nums.len() >= 7 {
                        keys.push(attrs_to_geometry(keys.len(), &nums));
                    }
                    collecting = false;
                    nums.clear();
                    in_angle = false;
                }
                TokenKind::Phandle(name) if in_angle && name == "key_physical_attrs" => {
                    if collecting && nums.len() >= 7 {
                        keys.push(attrs_to_geometry(keys.len(), &nums));
                    }
                    collecting = true;
                    nums.clear();
                }
                TokenKind::Ident(s) | TokenKind::ParenExpr(s) if in_angle && collecting => {
                    if let Some(n) = parse_int(s) {
                        nums.push(n);
                    }
                }
                _ => {}
            }
        }

        if !keys.is_empty() {
            let name = node
                .string_prop("display-name")
                .unwrap_or_else(|| node.name.clone());
            return Some(PhysicalLayout {
                name,
                source: LayoutSource::LocalDtsi(file_label.to_string()),
                keys,
            });
        }
    }

    for child in &node.children {
        if let Some(layout) = find_physical_layout(child, file_label) {
            return Some(layout);
        }
    }
    None
}

/// Converts ZMK `&key_physical_attrs w h x y r rx ry` (centi-units and centi-degrees clockwise)
/// to `KeyGeometry`.
pub fn attrs_to_geometry(index: usize, attrs: &[i64]) -> KeyGeometry {
    let w = attrs[0] as f32 / 100.0;
    let h = attrs[1] as f32 / 100.0;
    let x = attrs[2] as f32 / 100.0;
    let y = attrs[3] as f32 / 100.0;
    let r_deg = attrs[4] as f32 / 100.0;
    let rx = attrs[5] as f32 / 100.0;
    let ry = attrs[6] as f32 / 100.0;
    KeyGeometry {
        index,
        x,
        y,
        w,
        h,
        r_deg,
        rx,
        ry,
        half: None,
    }
}
