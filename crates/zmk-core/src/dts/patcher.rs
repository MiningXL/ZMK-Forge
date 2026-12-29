//! Lossless span-based surgical patcher and clean `.keymap` generator.

use thiserror::Error;

use crate::Span;
use crate::dts::model::{Binding, Combo, CustomBehavior, KeymapDoc, MacroDef};
use crate::dts::parser::parse_keymap;

#[derive(Debug, Error)]
pub enum PatchError {
    #[error("invalid span [{start}, {end}) for source length {len}")]
    OutOfBounds {
        start: usize,
        end: usize,
        len: usize,
    },
    #[error("overlapping patch spans detected")]
    Overlap,
    #[error("target element not found: {0}")]
    NotFound(String),
}

/// A byte-span text replacement inside a source document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextPatch {
    pub span: Span,
    pub replacement: String,
}

impl TextPatch {
    pub fn new(span: Span, replacement: impl Into<String>) -> Self {
        Self {
            span,
            replacement: replacement.into(),
        }
    }
}

/// Applies non-overlapping patches sorted from highest byte offset to lowest,
/// preserving every untouched byte of `source` verbatim.
pub fn apply_patches(source: &str, mut patches: Vec<TextPatch>) -> Result<String, PatchError> {
    if patches.is_empty() {
        return Ok(source.to_string());
    }

    for p in &patches {
        if p.span.start > p.span.end || p.span.end > source.len() {
            return Err(PatchError::OutOfBounds {
                start: p.span.start,
                end: p.span.end,
                len: source.len(),
            });
        }
    }

    patches.sort_by(|a, b| {
        b.span
            .start
            .cmp(&a.span.start)
            .then(b.span.end.cmp(&a.span.end))
    });

    for pair in patches.windows(2) {
        if pair[1].span.end > pair[0].span.start {
            return Err(PatchError::Overlap);
        }
    }

    let mut out = source.to_string();
    for p in patches {
        out.replace_range(p.span.start..p.span.end, &p.replacement);
    }
    Ok(out)
}

impl KeymapDoc {
    fn apply_and_reparse(&mut self, patches: Vec<TextPatch>) -> Result<(), PatchError> {
        let updated = apply_patches(&self.source, patches)?;
        *self = parse_keymap(&updated);
        Ok(())
    }

    /// Updates a single binding in place while preserving all surrounding whitespace & comments.
    pub fn set_binding(
        &mut self,
        layer_idx: usize,
        key_idx: usize,
        new_binding: &Binding,
    ) -> Result<(), PatchError> {
        let layer = self
            .layers
            .get(layer_idx)
            .ok_or_else(|| PatchError::NotFound(format!("layer {layer_idx}")))?;
        let target = layer
            .bindings
            .get(key_idx)
            .ok_or_else(|| PatchError::NotFound(format!("key {key_idx} on layer {layer_idx}")))?;

        let replacement = new_binding.to_dts();
        self.apply_and_reparse(vec![TextPatch::new(target.span, replacement)])
    }

    /// Updates multiple bindings on a single layer in one atomic patch.
    pub fn set_bindings_batch(
        &mut self,
        layer_idx: usize,
        updates: &[(usize, Binding)],
    ) -> Result<(), PatchError> {
        let layer = self
            .layers
            .get(layer_idx)
            .ok_or_else(|| PatchError::NotFound(format!("layer {layer_idx}")))?;
        let mut patches = Vec::with_capacity(updates.len());
        for (key_idx, binding) in updates {
            let target = layer
                .bindings
                .get(*key_idx)
                .ok_or_else(|| PatchError::NotFound(format!("key {key_idx}")))?;
            patches.push(TextPatch::new(target.span, binding.to_dts()));
        }
        self.apply_and_reparse(patches)
    }

    /// Renames a layer's `display-name` property (inserting one if missing).
    pub fn rename_layer(
        &mut self,
        layer_idx: usize,
        new_display_name: &str,
    ) -> Result<(), PatchError> {
        let layer = self
            .layers
            .get(layer_idx)
            .ok_or_else(|| PatchError::NotFound(format!("layer {layer_idx}")))?;
        let escaped = new_display_name.replace('"', "\\\"");
        let patch = if let Some(span) = layer.display_name_span {
            TextPatch::new(span, format!("\"{escaped}\""))
        } else {
            let open_brace = self.source[layer.node_span.start..layer.node_span.end]
                .find('{')
                .map(|rel| layer.node_span.start + rel + 1)
                .ok_or_else(|| PatchError::NotFound("layer opening brace".into()))?;
            TextPatch::new(
                Span::new(open_brace, open_brace),
                format!("\n            display-name = \"{escaped}\";"),
            )
        };
        self.apply_and_reparse(vec![patch])
    }

    /// Appends a new layer inside the `keymap` node.
    pub fn add_layer(
        &mut self,
        node_name: &str,
        display_name: &str,
        bindings: &[Binding],
    ) -> Result<(), PatchError> {
        let km_span = self
            .keymap_node_span
            .ok_or_else(|| PatchError::NotFound("keymap node".into()))?;
        let insert_pos = self.source[km_span.start..km_span.end]
            .rfind('}')
            .map(|rel| km_span.start + rel)
            .ok_or_else(|| PatchError::NotFound("keymap closing brace".into()))?;

        let formatted = format_layer_block(node_name, display_name, bindings);
        let prefix = if self.source[..insert_pos].ends_with('\n') {
            ""
        } else {
            "\n"
        };
        let snippet = format!("{prefix}\n{formatted}    ");
        self.apply_and_reparse(vec![TextPatch::new(
            Span::new(insert_pos, insert_pos),
            snippet,
        )])
    }

    /// Deletes a layer node by index.
    pub fn delete_layer(&mut self, layer_idx: usize) -> Result<(), PatchError> {
        let layer = self
            .layers
            .get(layer_idx)
            .ok_or_else(|| PatchError::NotFound(format!("layer {layer_idx}")))?;
        let span = expand_to_full_lines(&self.source, layer.node_span);
        self.apply_and_reparse(vec![TextPatch::new(span, "")])
    }

    /// Swaps two layers' positions in the `.keymap` source.
    pub fn move_layer(&mut self, idx_a: usize, idx_b: usize) -> Result<(), PatchError> {
        if idx_a == idx_b {
            return Ok(());
        }
        let a = self
            .layers
            .get(idx_a)
            .ok_or_else(|| PatchError::NotFound(format!("layer {idx_a}")))?;
        let b = self
            .layers
            .get(idx_b)
            .ok_or_else(|| PatchError::NotFound(format!("layer {idx_b}")))?;
        let text_a = a.node_span.slice(&self.source).to_string();
        let text_b = b.node_span.slice(&self.source).to_string();
        self.apply_and_reparse(vec![
            TextPatch::new(a.node_span, text_b),
            TextPatch::new(b.node_span, text_a),
        ])
    }

    /// Inserts or replaces a combo inside `combos { ... }`.
    pub fn upsert_combo(&mut self, idx: Option<usize>, combo: &Combo) -> Result<(), PatchError> {
        let block = format_combo_block(combo);
        if let Some(i) = idx {
            let existing = self
                .combos
                .get(i)
                .ok_or_else(|| PatchError::NotFound(format!("combo {i}")))?;
            self.apply_and_reparse(vec![TextPatch::new(
                existing.span,
                block.trim().to_string(),
            )])
        } else if let Some(container) = self.combos_node_span {
            let insert_pos = self.source[container.start..container.end]
                .rfind('}')
                .map(|rel| container.start + rel)
                .ok_or_else(|| PatchError::NotFound("combos closing brace".into()))?;
            self.apply_and_reparse(vec![TextPatch::new(
                Span::new(insert_pos, insert_pos),
                format!("\n        {block}    "),
            )])
        } else {
            let close = self
                .root_close_brace
                .ok_or_else(|| PatchError::NotFound("root closing brace".into()))?;
            let section = format!(
                "\n    combos {{\n        compatible = \"zmk,combos\";\n\n        {block}    }};\n"
            );
            self.apply_and_reparse(vec![TextPatch::new(Span::new(close, close), section)])
        }
    }

    pub fn delete_combo(&mut self, idx: usize) -> Result<(), PatchError> {
        let existing = self
            .combos
            .get(idx)
            .ok_or_else(|| PatchError::NotFound(format!("combo {idx}")))?;
        let span = expand_to_full_lines(&self.source, existing.span);
        self.apply_and_reparse(vec![TextPatch::new(span, "")])
    }

    /// Inserts or replaces a macro inside `macros { ... }`.
    pub fn upsert_macro(
        &mut self,
        idx: Option<usize>,
        macro_def: &MacroDef,
    ) -> Result<(), PatchError> {
        let block = format_macro_block(macro_def);
        if let Some(i) = idx {
            let existing = self
                .macros
                .get(i)
                .ok_or_else(|| PatchError::NotFound(format!("macro {i}")))?;
            self.apply_and_reparse(vec![TextPatch::new(
                existing.span,
                block.trim().to_string(),
            )])
        } else if let Some(container) = self.macros_node_span {
            let insert_pos = self.source[container.start..container.end]
                .rfind('}')
                .map(|rel| container.start + rel)
                .ok_or_else(|| PatchError::NotFound("macros closing brace".into()))?;
            self.apply_and_reparse(vec![TextPatch::new(
                Span::new(insert_pos, insert_pos),
                format!("\n        {block}    "),
            )])
        } else {
            let close = self
                .root_close_brace
                .ok_or_else(|| PatchError::NotFound("root closing brace".into()))?;
            let section = format!("\n    macros {{\n        {block}    }};\n");
            self.apply_and_reparse(vec![TextPatch::new(Span::new(close, close), section)])
        }
    }

    pub fn delete_macro(&mut self, idx: usize) -> Result<(), PatchError> {
        let existing = self
            .macros
            .get(idx)
            .ok_or_else(|| PatchError::NotFound(format!("macro {idx}")))?;
        let span = expand_to_full_lines(&self.source, existing.span);
        self.apply_and_reparse(vec![TextPatch::new(span, "")])
    }

    /// Inserts or replaces a custom behavior inside `behaviors { ... }`.
    pub fn upsert_behavior(
        &mut self,
        idx: Option<usize>,
        behavior: &CustomBehavior,
    ) -> Result<(), PatchError> {
        let block = format_behavior_block(behavior);
        if let Some(i) = idx {
            let existing = self
                .behaviors
                .get(i)
                .ok_or_else(|| PatchError::NotFound(format!("behavior {i}")))?;
            self.apply_and_reparse(vec![TextPatch::new(
                existing.span,
                block.trim().to_string(),
            )])
        } else if let Some(container) = self.behaviors_node_span {
            let insert_pos = self.source[container.start..container.end]
                .rfind('}')
                .map(|rel| container.start + rel)
                .ok_or_else(|| PatchError::NotFound("behaviors closing brace".into()))?;
            self.apply_and_reparse(vec![TextPatch::new(
                Span::new(insert_pos, insert_pos),
                format!("\n        {block}    "),
            )])
        } else {
            let close = self
                .root_close_brace
                .ok_or_else(|| PatchError::NotFound("root closing brace".into()))?;
            let section = format!("\n    behaviors {{\n        {block}    }};\n");
            self.apply_and_reparse(vec![TextPatch::new(Span::new(close, close), section)])
        }
    }

    pub fn delete_behavior(&mut self, idx: usize) -> Result<(), PatchError> {
        let existing = self
            .behaviors
            .get(idx)
            .ok_or_else(|| PatchError::NotFound(format!("behavior {idx}")))?;
        let span = expand_to_full_lines(&self.source, existing.span);
        self.apply_and_reparse(vec![TextPatch::new(span, "")])
    }
}

/// Generates a clean, formatted ZMK `.keymap` file from scratch.
pub fn generate_keymap(doc: &KeymapDoc) -> String {
    let mut out = String::new();
    out.push_str("#include <behaviors.dtsi>\n");
    out.push_str("#include <dt-bindings/zmk/keys.h>\n");
    out.push_str("#include <dt-bindings/zmk/bt.h>\n");
    out.push_str("#include <dt-bindings/zmk/outputs.h>\n\n");

    for d in &doc.defines {
        out.push_str(&format!("#define {} {}\n", d.name, d.value));
    }
    if !doc.defines.is_empty() {
        out.push('\n');
    }

    out.push_str("/ {\n");

    if !doc.behaviors.is_empty() {
        out.push_str("    behaviors {\n");
        for b in &doc.behaviors {
            out.push_str("        ");
            out.push_str(&format_behavior_block(b));
        }
        out.push_str("    };\n\n");
    }

    if !doc.combos.is_empty() {
        out.push_str("    combos {\n        compatible = \"zmk,combos\";\n\n");
        for c in &doc.combos {
            out.push_str("        ");
            out.push_str(&format_combo_block(c));
        }
        out.push_str("    };\n\n");
    }

    if !doc.macros.is_empty() {
        out.push_str("    macros {\n");
        for m in &doc.macros {
            out.push_str("        ");
            out.push_str(&format_macro_block(m));
        }
        out.push_str("    };\n\n");
    }

    out.push_str("    keymap {\n        compatible = \"zmk,keymap\";\n\n");
    for layer in &doc.layers {
        out.push_str(&format_layer_block(
            &layer.node_name,
            layer.title(),
            &layer.bindings,
        ));
    }
    out.push_str("    };\n};\n");
    out
}

fn format_layer_block(node_name: &str, display_name: &str, bindings: &[Binding]) -> String {
    let mut s = String::new();
    let safe_name = sanitize_node_name(node_name);
    s.push_str(&format!("        {safe_name} {{\n"));
    s.push_str(&format!(
        "            display-name = \"{}\";\n",
        display_name.replace('"', "\\\"")
    ));
    s.push_str("            bindings = <\n");
    for chunk in bindings.chunks(10) {
        s.push_str("                ");
        let line: Vec<String> = chunk.iter().map(Binding::to_dts).collect();
        s.push_str(&line.join("  "));
        s.push('\n');
    }
    s.push_str("            >;\n        };\n\n");
    s
}

fn format_combo_block(combo: &Combo) -> String {
    let mut s = String::new();
    let safe = sanitize_node_name(&combo.name);
    s.push_str(&format!("{safe} {{\n"));
    if let Some(t) = combo.timeout_ms {
        s.push_str(&format!("            timeout-ms = <{t}>;\n"));
    }
    if let Some(idle) = combo.require_prior_idle_ms {
        s.push_str(&format!("            require-prior-idle-ms = <{idle}>;\n"));
    }
    let positions: Vec<String> = combo
        .key_positions
        .iter()
        .map(ToString::to_string)
        .collect();
    s.push_str(&format!(
        "            key-positions = <{}>;\n",
        positions.join(" ")
    ));
    s.push_str(&format!(
        "            bindings = <{}>;\n",
        combo.binding.to_dts()
    ));
    if let Some(layers) = &combo.layers
        && !layers.is_empty()
    {
        s.push_str(&format!("            layers = <{}>;\n", layers.join(" ")));
    }
    s.push_str("        };\n");
    s
}

fn format_macro_block(m: &MacroDef) -> String {
    let mut s = String::new();
    let safe = sanitize_node_name(&m.name);
    let header = match &m.label {
        Some(lbl) if !lbl.is_empty() => format!("{}: {safe}", sanitize_node_name(lbl)),
        _ => format!("{safe}: {safe}"),
    };
    s.push_str(&format!("{header} {{\n"));
    s.push_str("            compatible = \"zmk,behavior-macro\";\n");
    s.push_str(&format!(
        "            #binding-cells = <{}>;\n",
        m.binding_cells
    ));
    if let Some(w) = m.wait_ms {
        s.push_str(&format!("            wait-ms = <{w}>;\n"));
    }
    if let Some(t) = m.tap_ms {
        s.push_str(&format!("            tap-ms = <{t}>;\n"));
    }
    let seq: Vec<String> = m.bindings.iter().map(Binding::to_dts).collect();
    s.push_str(&format!("            bindings = <{}>;\n", seq.join(" ")));
    s.push_str("        };\n");
    s
}

fn format_behavior_block(b: &CustomBehavior) -> String {
    let mut s = String::new();
    let safe = sanitize_node_name(&b.name);
    let header = match &b.label {
        Some(lbl) if !lbl.is_empty() => format!("{}: {safe}", sanitize_node_name(lbl)),
        _ => format!("{safe}: {safe}"),
    };
    s.push_str(&format!("{header} {{\n"));
    s.push_str(&format!(
        "            compatible = \"{}\";\n",
        b.kind.compatible()
    ));
    s.push_str(&format!(
        "            #binding-cells = <{}>;\n",
        b.binding_cells
    ));
    if let Some(flavor) = &b.flavor
        && !flavor.is_empty()
    {
        s.push_str(&format!("            flavor = \"{flavor}\";\n"));
    }
    if let Some(t) = b.tapping_term_ms {
        s.push_str(&format!("            tapping-term-ms = <{t}>;\n"));
    }
    if let Some(q) = b.quick_tap_ms {
        s.push_str(&format!("            quick-tap-ms = <{q}>;\n"));
    }
    if let Some(idle) = b.require_prior_idle_ms {
        s.push_str(&format!("            require-prior-idle-ms = <{idle}>;\n"));
    }
    if !b.hold_trigger_key_positions.is_empty() {
        let pos: Vec<String> = b
            .hold_trigger_key_positions
            .iter()
            .map(ToString::to_string)
            .collect();
        s.push_str(&format!(
            "            hold-trigger-key-positions = <{}>;\n",
            pos.join(" ")
        ));
    }
    if let Some(mods) = &b.mods
        && !mods.is_empty()
    {
        s.push_str(&format!("            mods = <{mods}>;\n"));
    }
    if let Some(km) = &b.keep_mods
        && !km.is_empty()
    {
        s.push_str(&format!("            keep-mods = <{km}>;\n"));
    }
    if !b.bindings.is_empty() {
        let parts: Vec<String> = b
            .bindings
            .iter()
            .map(|x| format!("<{}>", x.to_dts()))
            .collect();
        s.push_str(&format!("            bindings = {};\n", parts.join(", ")));
    }
    s.push_str("        };\n");
    s
}

fn expand_to_full_lines(source: &str, span: Span) -> Span {
    let mut start = span.start;
    while start > 0 && matches!(source.as_bytes()[start - 1], b' ' | b'\t') {
        start -= 1;
    }
    let mut end = span.end;
    if end < source.len() && source.as_bytes()[end] == b'\r' {
        end += 1;
    }
    if end < source.len() && source.as_bytes()[end] == b'\n' {
        end += 1;
    }
    Span::new(start, end)
}

fn sanitize_node_name(raw: &str) -> String {
    let out: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty() {
        "item".to_string()
    } else {
        out
    }
}
