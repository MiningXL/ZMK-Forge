//! Typed domain model for parsed ZMK `.keymap` documents.

use serde::{Deserialize, Serialize};

use crate::{Diagnostic, Span};

/// A `#define NAME VALUE` symbol captured from preprocessor lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefineSymbol {
    pub name: String,
    pub value: String,
    pub numeric_value: Option<i64>,
    pub span: Span,
}

/// A single ZMK key binding such as `&kp A`, `&lt 1 SPACE`, `&bt BT_SEL 0`, or `&trans`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Binding {
    /// Behavior phandle name without leading `&` (e.g. `"kp"`, `"mt"`, `"hrm"`).
    pub behavior: String,
    /// Parameter tokens (e.g. `["LCTRL", "A"]`).
    pub params: Vec<String>,
    /// Verbatim text of the binding (e.g. `"&hrm LCTRL A"`).
    pub raw: String,
    /// Byte span in `KeymapDoc::source` (zero-length if synthetically created).
    pub span: Span,
}

impl Binding {
    pub fn new(behavior: impl Into<String>, params: Vec<String>) -> Self {
        let behavior = behavior.into();
        let behavior_clean = behavior.trim_start_matches('&').to_string();
        let raw = if params.is_empty() {
            format!("&{behavior_clean}")
        } else {
            format!("&{behavior_clean} {}", params.join(" "))
        };
        Self {
            behavior: behavior_clean,
            params,
            raw,
            span: Span::default(),
        }
    }

    pub fn from_raw(input: &str) -> Self {
        let trimmed = input.trim();
        let mut parts = split_binding_tokens(trimmed);
        if parts.is_empty() {
            return Self::new("none", vec![]);
        }
        let first = parts.remove(0);
        let behavior = first.trim_start_matches('&').to_string();
        let raw = if parts.is_empty() {
            format!("&{behavior}")
        } else {
            format!("&{behavior} {}", parts.join(" "))
        };
        Self {
            behavior,
            params: parts,
            raw,
            span: Span::default(),
        }
    }

    pub fn to_dts(&self) -> String {
        if self.params.is_empty() {
            format!("&{}", self.behavior.trim_start_matches('&'))
        } else {
            format!(
                "&{} {}",
                self.behavior.trim_start_matches('&'),
                self.params.join(" ")
            )
        }
    }

    pub fn trans() -> Self {
        Self::new("trans", vec![])
    }

    pub fn none() -> Self {
        Self::new("none", vec![])
    }

    pub fn kp(code: impl Into<String>) -> Self {
        Self::new("kp", vec![code.into()])
    }
}

fn split_binding_tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0usize;
    for ch in s.chars() {
        match ch {
            '(' => {
                depth += 1;
                cur.push(ch);
            }
            ')' => {
                depth = depth.saturating_sub(1);
                cur.push(ch);
            }
            c if c.is_whitespace() && depth == 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// A single layer inside the `keymap { compatible = "zmk,keymap"; ... }` node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layer {
    pub node_name: String,
    pub display_name: Option<String>,
    pub display_name_span: Option<Span>,
    pub bindings: Vec<Binding>,
    pub node_span: Span,
    pub bindings_span: Option<Span>,
}

impl Layer {
    pub fn title(&self) -> &str {
        self.display_name
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&self.node_name)
    }
}

/// A ZMK combo definition inside `combos { ... }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Combo {
    pub name: String,
    pub key_positions: Vec<u32>,
    pub binding: Binding,
    pub timeout_ms: Option<u32>,
    pub layers: Option<Vec<String>>,
    pub require_prior_idle_ms: Option<u32>,
    pub span: Span,
}

/// A ZMK macro definition inside `macros { ... }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroDef {
    pub label: Option<String>,
    pub name: String,
    pub binding_cells: u32,
    pub wait_ms: Option<u32>,
    pub tap_ms: Option<u32>,
    pub bindings: Vec<Binding>,
    pub span: Span,
}

impl MacroDef {
    pub fn phandle(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CustomBehaviorKind {
    HoldTap,
    ModMorph,
    TapDance,
    Other(String),
}

impl CustomBehaviorKind {
    pub fn compatible(&self) -> &str {
        match self {
            Self::HoldTap => "zmk,behavior-hold-tap",
            Self::ModMorph => "zmk,behavior-mod-morph",
            Self::TapDance => "zmk,behavior-tap-dance",
            Self::Other(s) => s.as_str(),
        }
    }

    pub fn display_name(&self) -> &str {
        match self {
            Self::HoldTap => "Hold-Tap",
            Self::ModMorph => "Mod-Morph",
            Self::TapDance => "Tap-Dance",
            Self::Other(s) => s.as_str(),
        }
    }
}

/// A custom ZMK behavior inside `behaviors { ... }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomBehavior {
    pub label: Option<String>,
    pub name: String,
    pub kind: CustomBehaviorKind,
    pub compatible: String,
    pub binding_cells: u32,
    pub flavor: Option<String>,
    pub tapping_term_ms: Option<u32>,
    pub quick_tap_ms: Option<u32>,
    pub require_prior_idle_ms: Option<u32>,
    pub hold_trigger_key_positions: Vec<u32>,
    pub bindings: Vec<Binding>,
    pub mods: Option<String>,
    pub keep_mods: Option<String>,
    pub span: Span,
}

impl CustomBehavior {
    pub fn phandle(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.name)
    }
}

/// A ZMK conditional layer (`if-layers` -> `then-layer`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConditionalLayer {
    pub name: String,
    pub if_layers: Vec<String>,
    pub then_layer: String,
    pub span: Span,
}

/// Full parsed `.keymap` document retaining the untouched source text and exact spans.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeymapDoc {
    pub source: String,
    pub defines: Vec<DefineSymbol>,
    pub keymap_node_span: Option<Span>,
    pub layers: Vec<Layer>,
    pub combos_node_span: Option<Span>,
    pub combos: Vec<Combo>,
    pub macros_node_span: Option<Span>,
    pub macros: Vec<MacroDef>,
    pub behaviors_node_span: Option<Span>,
    pub behaviors: Vec<CustomBehavior>,
    pub conditional_layers_node_span: Option<Span>,
    pub conditional_layers: Vec<ConditionalLayer>,
    pub root_close_brace: Option<usize>,
    pub diagnostics: Vec<Diagnostic>,
}

impl KeymapDoc {
    /// Resolves a layer token (numeric string or `#define` alias) to a zero-based layer index.
    pub fn resolve_layer_index(&self, token: &str) -> Option<usize> {
        let trimmed = token.trim();
        if let Ok(n) = trimmed.parse::<usize>() {
            return Some(n);
        }
        self.defines
            .iter()
            .find(|d| d.name == trimmed)
            .and_then(|d| d.numeric_value)
            .and_then(|n| usize::try_from(n).ok())
    }

    /// Returns the `#define` name matching a layer index, if any.
    pub fn layer_define_name(&self, idx: usize) -> Option<&str> {
        self.defines
            .iter()
            .find(|d| d.numeric_value == Some(idx as i64))
            .map(|d| d.name.as_str())
    }

    /// Returns human-friendly label for a layer index.
    pub fn layer_display_label(&self, idx: usize) -> String {
        if let Some(layer) = self.layers.get(idx) {
            layer.title().to_string()
        } else if let Some(def) = self.layer_define_name(idx) {
            def.to_string()
        } else {
            format!("L{idx}")
        }
    }

    /// Lists all custom behavior and macro phandles available in this keymap.
    pub fn custom_phandles(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for b in &self.behaviors {
            out.push((
                b.phandle().to_string(),
                format!("Custom {}", b.kind.display_name()),
            ));
        }
        for m in &self.macros {
            out.push((m.phandle().to_string(), "Macro".to_string()));
        }
        out
    }
}
