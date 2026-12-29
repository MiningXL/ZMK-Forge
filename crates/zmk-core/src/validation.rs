//! Static validation checks for ZMK repositories.

use std::collections::HashSet;

use crate::Diagnostic;
use crate::layout::PhysicalLayout;
use crate::workspace::ZmkRepo;

/// Validates the currently open ZMK repository against the resolved physical layout.
pub fn validate_repo(repo: &ZmkRepo, layout: &PhysicalLayout) -> Vec<Diagnostic> {
    let mut out = Vec::new();

    let Some(doc) = &repo.keymap else {
        out.push(Diagnostic::warning(
            "workspace",
            "No .keymap file found in repository",
            None,
        ));
        return out;
    };

    out.extend(doc.diagnostics.clone());

    let layer_count = doc.layers.len();
    let expected_keys = layout.keys.len();

    // Check layer binding counts consistency & vs physical layout
    for (idx, layer) in doc.layers.iter().enumerate() {
        if layer.bindings.len() != expected_keys {
            out.push(Diagnostic::warning(
                format!("layer '{}' (#{idx})", layer.title()),
                format!(
                    "Has {} bindings, but active physical layout '{}' expects {expected_keys}.",
                    layer.bindings.len(),
                    layout.name
                ),
                layer.bindings_span,
            ));
        }

        // Check dangling layer references
        for (key_idx, b) in layer.bindings.iter().enumerate() {
            let layer_param = match b.behavior.as_str() {
                "mo" | "to" | "tog" | "sl" | "lt" => b.params.first(),
                _ => None,
            };
            if let Some(tok) = layer_param {
                match doc.resolve_layer_index(tok) {
                    Some(target) if target >= layer_count => {
                        out.push(Diagnostic::error(
                            format!("layer '{}' key #{key_idx}", layer.title()),
                            format!(
                                "Binding '{}' targets layer {target}, but only {layer_count} layer(s) exist.",
                                b.to_dts()
                            ),
                            Some(b.span),
                        ));
                    }
                    None => {
                        out.push(Diagnostic::warning(
                            format!("layer '{}' key #{key_idx}", layer.title()),
                            format!("Unresolved layer identifier '{tok}' in '{}'.", b.to_dts()),
                            Some(b.span),
                        ));
                    }
                    _ => {}
                }
            }
        }
    }

    // Check combo key positions
    let max_pos = doc
        .layers
        .first()
        .map(|l| l.bindings.len())
        .unwrap_or(expected_keys);
    for combo in &doc.combos {
        if combo.key_positions.len() < 2 {
            out.push(Diagnostic::warning(
                format!("combo '{}'", combo.name),
                "Combo should have at least 2 key-positions.",
                Some(combo.span),
            ));
        }
        for &pos in &combo.key_positions {
            if (pos as usize) >= max_pos {
                out.push(Diagnostic::error(
                    format!("combo '{}'", combo.name),
                    format!(
                        "key-position {pos} is out of range (keymap has {max_pos} positions)."
                    ),
                    Some(combo.span),
                ));
            }
        }
    }

    // Duplicate behavior / macro labels
    let mut seen_labels = HashSet::new();
    for b in &doc.behaviors {
        let ph = b.phandle();
        if !seen_labels.insert(ph.to_string()) {
            out.push(Diagnostic::error(
                format!("behavior '{}'", b.name),
                format!("Duplicate behavior/macro label '&{ph}'."),
                Some(b.span),
            ));
        }
    }
    for m in &doc.macros {
        let ph = m.phandle();
        if !seen_labels.insert(ph.to_string()) {
            out.push(Diagnostic::error(
                format!("macro '{}'", m.name),
                format!("Duplicate behavior/macro label '&{ph}'."),
                Some(m.span),
            ));
        }
    }

    if repo.build_matrix.include.is_empty() {
        out.push(Diagnostic::warning(
            "build.yaml",
            "No build targets defined in build.yaml.",
            None,
        ));
    }

    out
}
