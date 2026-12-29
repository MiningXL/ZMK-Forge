//! Recursive-descent CST parser extracting ZMK keymap semantics with exact byte spans.

use crate::dts::lexer::{Token, TokenKind, tokenize};
use crate::dts::model::{
    Binding, Combo, ConditionalLayer, CustomBehavior, CustomBehaviorKind, DefineSymbol, KeymapDoc,
    Layer, MacroDef,
};
use crate::{Diagnostic, Span};

/// Lightweight parsed Devicetree node preserving exact spans and raw property token ranges.
#[derive(Debug, Clone)]
pub struct DtsNode {
    pub label: Option<String>,
    pub name: String,
    pub properties: Vec<DtsProperty>,
    pub children: Vec<DtsNode>,
    pub span: Span,
    pub close_brace: usize,
}

impl DtsNode {
    pub fn prop(&self, name: &str) -> Option<&DtsProperty> {
        self.properties.iter().find(|p| p.name == name)
    }

    pub fn string_prop(&self, name: &str) -> Option<String> {
        let prop = self.prop(name)?;
        prop.tokens.iter().find_map(|t| match &t.kind {
            TokenKind::StringLit(s) => Some(s.clone()),
            _ => None,
        })
    }

    pub fn compatible(&self) -> Option<String> {
        self.string_prop("compatible")
    }
}

#[derive(Debug, Clone)]
pub struct DtsProperty {
    pub name: String,
    pub tokens: Vec<Token>,
    pub value_span: Option<Span>,
    pub span: Span,
}

impl DtsProperty {
    /// Returns tokens strictly inside the first `< ... >` cell array, if present.
    pub fn first_cell_tokens(&self) -> Option<&[Token]> {
        let start = self
            .tokens
            .iter()
            .position(|t| matches!(t.kind, TokenKind::LAngle))?;
        let end = self.tokens[start + 1..]
            .iter()
            .position(|t| matches!(t.kind, TokenKind::RAngle))?;
        Some(&self.tokens[start + 1..start + 1 + end])
    }

    /// Returns inner byte span of the first `< ... >` cell array.
    pub fn first_cell_inner_span(&self) -> Option<Span> {
        let start_idx = self
            .tokens
            .iter()
            .position(|t| matches!(t.kind, TokenKind::LAngle))?;
        let end_rel = self.tokens[start_idx + 1..]
            .iter()
            .position(|t| matches!(t.kind, TokenKind::RAngle))?;
        let open = self.tokens[start_idx].span.end;
        let close = self.tokens[start_idx + 1 + end_rel].span.start;
        Some(Span::new(open, close))
    }

    /// Parses all unsigned integers from cell arrays (`<1 2 3>`).
    pub fn cell_u32s(&self) -> Vec<u32> {
        let mut out = Vec::new();
        let mut in_angle = false;
        for t in &self.tokens {
            match &t.kind {
                TokenKind::LAngle => in_angle = true,
                TokenKind::RAngle => in_angle = false,
                TokenKind::Ident(s) if in_angle => {
                    if let Some(n) = parse_int(s)
                        && let Ok(u) = u32::try_from(n)
                    {
                        out.push(u);
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// Parses raw cell tokens across all `< ... >` blocks (useful for `layers = <BASE>;` or `if-layers = <LOWER RAISE>;`).
    pub fn cell_raw_tokens(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut in_angle = false;
        for t in &self.tokens {
            match &t.kind {
                TokenKind::LAngle => in_angle = true,
                TokenKind::RAngle => in_angle = false,
                TokenKind::Ident(s) if in_angle => out.push(s.clone()),
                TokenKind::ParenExpr(s) if in_angle => out.push(s.clone()),
                _ => {}
            }
        }
        out
    }

    pub fn first_u32(&self) -> Option<u32> {
        self.cell_u32s().into_iter().next()
    }
}

/// Parses a ZMK `.keymap` document losslessly while preserving the original source and byte spans.
pub fn parse_keymap(source: &str) -> KeymapDoc {
    let all_tokens = tokenize(source);
    let mut defines = Vec::new();
    let mut tokens = Vec::with_capacity(all_tokens.len());

    for tok in all_tokens {
        if tok.is_trivia() {
            continue;
        }
        if let TokenKind::Preprocessor(ref line) = tok.kind {
            if let Some(def) = parse_define(line, tok.span) {
                defines.push(def);
            }
            continue;
        }
        tokens.push(tok);
    }

    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
        diagnostics: Vec::new(),
    };

    let root_nodes = parser.parse_top_level();

    let mut doc = KeymapDoc {
        source: source.to_string(),
        defines,
        keymap_node_span: None,
        layers: Vec::new(),
        combos_node_span: None,
        combos: Vec::new(),
        macros_node_span: None,
        macros: Vec::new(),
        behaviors_node_span: None,
        behaviors: Vec::new(),
        conditional_layers_node_span: None,
        conditional_layers: Vec::new(),
        root_close_brace: None,
        diagnostics: parser.diagnostics,
    };

    for root in &root_nodes {
        if root.name == "/" {
            doc.root_close_brace = Some(root.close_brace);
            extract_from_container(root, source, &mut doc);
        } else {
            extract_single_node(root, source, &mut doc);
        }
    }

    doc
}

/// Parses all top-level DTS nodes from any `.dtsi` / `.keymap` string.
pub fn parse_dts_nodes(source: &str) -> (Vec<DtsNode>, Vec<Diagnostic>) {
    let tokens: Vec<Token> = tokenize(source)
        .into_iter()
        .filter(|t| !t.is_trivia() && !matches!(t.kind, TokenKind::Preprocessor(_)))
        .collect();
    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
        diagnostics: Vec::new(),
    };
    let nodes = parser.parse_top_level();
    (nodes, parser.diagnostics)
}

fn extract_from_container(container: &DtsNode, source: &str, doc: &mut KeymapDoc) {
    for child in &container.children {
        extract_single_node(child, source, doc);
    }
}

fn extract_single_node(node: &DtsNode, source: &str, doc: &mut KeymapDoc) {
    let compat = node.compatible();
    match (node.name.as_str(), compat.as_deref()) {
        ("keymap", _) | (_, Some("zmk,keymap")) => {
            doc.keymap_node_span = Some(node.span);
            for child in &node.children {
                if let Some(bindings_prop) = child.prop("bindings") {
                    let bindings = parse_bindings_from_prop(bindings_prop, source);
                    let display_name_prop = child.prop("display-name");
                    let display_name = display_name_prop.and_then(|p| {
                        p.tokens.iter().find_map(|t| match &t.kind {
                            TokenKind::StringLit(s) => Some(s.clone()),
                            _ => None,
                        })
                    });
                    let display_name_span = display_name_prop.and_then(|p| p.value_span);
                    doc.layers.push(Layer {
                        node_name: child.name.clone(),
                        display_name,
                        display_name_span,
                        bindings,
                        node_span: child.span,
                        bindings_span: bindings_prop.first_cell_inner_span(),
                    });
                }
            }
        }
        ("combos", _) | (_, Some("zmk,combos")) => {
            doc.combos_node_span = Some(node.span);
            for child in &node.children {
                let key_positions = child
                    .prop("key-positions")
                    .map(DtsProperty::cell_u32s)
                    .unwrap_or_default();
                let binding = child
                    .prop("bindings")
                    .and_then(|p| parse_bindings_from_prop(p, source).into_iter().next())
                    .unwrap_or_else(Binding::none);
                let timeout_ms = child.prop("timeout-ms").and_then(DtsProperty::first_u32);
                let require_prior_idle_ms = child
                    .prop("require-prior-idle-ms")
                    .and_then(DtsProperty::first_u32);
                let layers = child.prop("layers").map(DtsProperty::cell_raw_tokens);
                doc.combos.push(Combo {
                    name: child.name.clone(),
                    key_positions,
                    binding,
                    timeout_ms,
                    layers,
                    require_prior_idle_ms,
                    span: child.span,
                });
            }
        }
        ("macros", _) => {
            doc.macros_node_span = Some(node.span);
            for child in &node.children {
                doc.macros.push(parse_macro_node(child, source));
            }
        }
        ("behaviors", _) => {
            doc.behaviors_node_span = Some(node.span);
            for child in &node.children {
                if child
                    .compatible()
                    .is_some_and(|c| c.starts_with("zmk,behavior-macro"))
                {
                    doc.macros.push(parse_macro_node(child, source));
                } else {
                    doc.behaviors.push(parse_behavior_node(child, source));
                }
            }
        }
        ("conditional_layers", _) | (_, Some("zmk,conditional-layers")) => {
            doc.conditional_layers_node_span = Some(node.span);
            for child in &node.children {
                let if_layers = child
                    .prop("if-layers")
                    .map(DtsProperty::cell_raw_tokens)
                    .unwrap_or_default();
                let then_layer = child
                    .prop("then-layer")
                    .and_then(|p| p.cell_raw_tokens().into_iter().next())
                    .unwrap_or_default();
                doc.conditional_layers.push(ConditionalLayer {
                    name: child.name.clone(),
                    if_layers,
                    then_layer,
                    span: child.span,
                });
            }
        }
        _ => {}
    }
}

fn parse_macro_node(child: &DtsNode, source: &str) -> MacroDef {
    let bindings = child
        .prop("bindings")
        .map(|p| parse_bindings_from_prop(p, source))
        .unwrap_or_default();
    MacroDef {
        label: child.label.clone(),
        name: child.name.clone(),
        binding_cells: child
            .prop("#binding-cells")
            .and_then(DtsProperty::first_u32)
            .unwrap_or(0),
        wait_ms: child.prop("wait-ms").and_then(DtsProperty::first_u32),
        tap_ms: child.prop("tap-ms").and_then(DtsProperty::first_u32),
        bindings,
        span: child.span,
    }
}

fn parse_behavior_node(child: &DtsNode, source: &str) -> CustomBehavior {
    let compatible = child.compatible().unwrap_or_default();
    let kind = match compatible.as_str() {
        "zmk,behavior-hold-tap" => CustomBehaviorKind::HoldTap,
        "zmk,behavior-mod-morph" => CustomBehaviorKind::ModMorph,
        "zmk,behavior-tap-dance" => CustomBehaviorKind::TapDance,
        other => CustomBehaviorKind::Other(other.to_string()),
    };
    let bindings = child
        .prop("bindings")
        .map(|p| parse_bindings_from_prop(p, source))
        .unwrap_or_default();
    let mods = child.prop("mods").and_then(|p| {
        let toks = p.cell_raw_tokens();
        (!toks.is_empty()).then(|| toks.join(" "))
    });
    let keep_mods = child.prop("keep-mods").and_then(|p| {
        let toks = p.cell_raw_tokens();
        (!toks.is_empty()).then(|| toks.join(" "))
    });
    CustomBehavior {
        label: child.label.clone(),
        name: child.name.clone(),
        kind,
        compatible,
        binding_cells: child
            .prop("#binding-cells")
            .and_then(DtsProperty::first_u32)
            .unwrap_or(2),
        flavor: child.string_prop("flavor"),
        tapping_term_ms: child
            .prop("tapping-term-ms")
            .and_then(DtsProperty::first_u32),
        quick_tap_ms: child.prop("quick-tap-ms").and_then(DtsProperty::first_u32),
        require_prior_idle_ms: child
            .prop("require-prior-idle-ms")
            .and_then(DtsProperty::first_u32),
        hold_trigger_key_positions: child
            .prop("hold-trigger-key-positions")
            .map(DtsProperty::cell_u32s)
            .unwrap_or_default(),
        bindings,
        mods,
        keep_mods,
        span: child.span,
    }
}

/// Segments a `bindings = < ... >` property (supporting comma-separated cells too like `<&kp>, <&kp>;`)
/// into typed `Binding` values with exact byte spans.
pub fn parse_bindings_from_prop(prop: &DtsProperty, source: &str) -> Vec<Binding> {
    let mut bindings = Vec::new();
    let mut in_angle = false;
    let mut cur_behavior: Option<String> = None;
    let mut cur_params: Vec<String> = Vec::new();
    let mut cur_start = 0usize;
    let mut cur_end = 0usize;

    let flush = |out: &mut Vec<Binding>,
                 behavior: &mut Option<String>,
                 params: &mut Vec<String>,
                 start: usize,
                 end: usize| {
        if let Some(beh) = behavior.take() {
            let span = Span::new(start, end);
            let raw = span.slice(source).to_string();
            out.push(Binding {
                behavior: beh,
                params: std::mem::take(params),
                raw,
                span,
            });
        }
    };

    for tok in &prop.tokens {
        match &tok.kind {
            TokenKind::LAngle => {
                in_angle = true;
            }
            TokenKind::RAngle => {
                flush(
                    &mut bindings,
                    &mut cur_behavior,
                    &mut cur_params,
                    cur_start,
                    cur_end,
                );
                in_angle = false;
            }
            TokenKind::Comma if !in_angle => {
                flush(
                    &mut bindings,
                    &mut cur_behavior,
                    &mut cur_params,
                    cur_start,
                    cur_end,
                );
            }
            TokenKind::Phandle(name) if in_angle => {
                flush(
                    &mut bindings,
                    &mut cur_behavior,
                    &mut cur_params,
                    cur_start,
                    cur_end,
                );
                cur_behavior = Some(name.clone());
                cur_start = tok.span.start;
                cur_end = tok.span.end;
            }
            TokenKind::Ident(s) | TokenKind::ParenExpr(s) if in_angle => {
                if cur_behavior.is_some() {
                    cur_params.push(s.clone());
                    cur_end = tok.span.end;
                }
            }
            TokenKind::StringLit(_) if in_angle && cur_behavior.is_some() => {
                cur_params.push(tok.raw(source).to_string());
                cur_end = tok.span.end;
            }
            _ => {}
        }
    }

    flush(
        &mut bindings,
        &mut cur_behavior,
        &mut cur_params,
        cur_start,
        cur_end,
    );
    bindings
}

fn parse_define(line: &str, span: Span) -> Option<DefineSymbol> {
    let rest = line.trim().strip_prefix("#define")?.trim();
    let mut parts = rest.splitn(2, |c: char| c.is_whitespace());
    let name = parts.next()?.trim().to_string();
    if name.is_empty() || name.contains('(') {
        return None;
    }
    let val_raw = parts.next().unwrap_or("").trim();
    // Strip trailing inline comments
    let value = val_raw
        .split("//")
        .next()
        .unwrap_or("")
        .split("/*")
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    let numeric_value = parse_int(&value);
    Some(DefineSymbol {
        name,
        value,
        numeric_value,
        span,
    })
}

pub(crate) fn parse_int(s: &str) -> Option<i64> {
    let trimmed = s.trim();
    let inner = trimmed
        .strip_prefix('(')
        .and_then(|x| x.strip_suffix(')'))
        .unwrap_or(trimmed)
        .trim();
    if let Some(hex) = inner
        .strip_prefix("0x")
        .or_else(|| inner.strip_prefix("0X"))
    {
        i64::from_str_radix(hex, 16).ok()
    } else {
        inner.parse::<i64>().ok()
    }
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Token> {
        self.tokens.get(self.pos)
    }

    fn peek_n(&self, n: usize) -> Option<&'a Token> {
        self.tokens.get(self.pos + n)
    }

    fn next(&mut self) -> Option<&'a Token> {
        let tok = self.tokens.get(self.pos);
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    fn parse_top_level(&mut self) -> Vec<DtsNode> {
        let mut nodes = Vec::new();
        while let Some(tok) = self.peek() {
            match &tok.kind {
                TokenKind::Slash => {
                    if let Some(node) = self.parse_node(None) {
                        nodes.push(node);
                    }
                }
                TokenKind::Ident(_) | TokenKind::Phandle(_) => {
                    if let Some(node) = self.parse_node_or_skip() {
                        nodes.push(node);
                    }
                }
                _ => {
                    self.next();
                }
            }
        }
        nodes
    }

    fn parse_node_or_skip(&mut self) -> Option<DtsNode> {
        let start_pos = self.pos;
        let label = if let (
            Some(Token {
                kind: TokenKind::Ident(l),
                ..
            }),
            Some(Token {
                kind: TokenKind::Colon,
                ..
            }),
        ) = (self.peek(), self.peek_n(1))
        {
            self.next();
            self.next();
            Some(l.clone())
        } else {
            None
        };

        if matches!(
            (self.peek(), self.peek_n(1)),
            (
                Some(Token {
                    kind: TokenKind::Ident(_) | TokenKind::Phandle(_),
                    ..
                }),
                Some(Token {
                    kind: TokenKind::LBrace,
                    ..
                })
            )
        ) {
            return self.parse_node(label);
        }

        // Skip unrecognized top-level statement up to ';' or '}'
        if self.pos == start_pos {
            self.next();
        }
        None
    }

    fn parse_node(&mut self, label: Option<String>) -> Option<DtsNode> {
        let name_tok = self.next()?;
        let start = name_tok.span.start;
        let name = match &name_tok.kind {
            TokenKind::Slash => "/".to_string(),
            TokenKind::Ident(s) => s.clone(),
            TokenKind::Phandle(s) => format!("&{s}"),
            _ => return None,
        };

        if !matches!(self.peek().map(|t| &t.kind), Some(TokenKind::LBrace)) {
            self.diagnostics.push(Diagnostic::error(
                "keymap",
                format!("Expected '{{' after node '{name}'"),
                Some(name_tok.span),
            ));
            return None;
        }
        self.next(); // '{'

        let mut properties = Vec::new();
        let mut children = Vec::new();
        let mut close_brace = start;

        while let Some(tok) = self.peek() {
            if matches!(tok.kind, TokenKind::RBrace) {
                close_brace = tok.span.start;
                let mut end = tok.span.end;
                self.next();
                if let Some(semi) = self.peek()
                    && matches!(semi.kind, TokenKind::Semicolon)
                {
                    end = semi.span.end;
                    self.next();
                }
                return Some(DtsNode {
                    label,
                    name,
                    properties,
                    children,
                    span: Span::new(start, end),
                    close_brace,
                });
            }

            // Child node with label: `label: name { ... };`
            if let (
                Some(Token {
                    kind: TokenKind::Ident(lbl),
                    ..
                }),
                Some(Token {
                    kind: TokenKind::Colon,
                    ..
                }),
            ) = (self.peek(), self.peek_n(1))
            {
                let lbl = lbl.clone();
                self.next();
                self.next();
                if let Some(child) = self.parse_node(Some(lbl)) {
                    children.push(child);
                }
                continue;
            }

            // Child node without label: `name { ... };`
            if let (
                Some(Token {
                    kind: TokenKind::Ident(_),
                    ..
                }),
                Some(Token {
                    kind: TokenKind::LBrace,
                    ..
                }),
            ) = (self.peek(), self.peek_n(1))
            {
                if let Some(child) = self.parse_node(None) {
                    children.push(child);
                }
                continue;
            }

            // Property: `name = ... ;` or boolean flag `name ;`
            if let TokenKind::Ident(prop_name) = &tok.kind {
                let prop_name = prop_name.clone();
                let prop_start = tok.span.start;
                self.next();

                let mut prop_tokens = Vec::new();
                let mut value_span: Option<Span> = None;
                let mut prop_end = prop_start;

                if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Equals)) {
                    self.next();
                    while let Some(vt) = self.peek() {
                        if matches!(vt.kind, TokenKind::Semicolon) {
                            prop_end = vt.span.end;
                            self.next();
                            break;
                        }
                        // Recover gracefully if semicolon was omitted before '}'
                        if matches!(vt.kind, TokenKind::RBrace) {
                            self.diagnostics.push(Diagnostic::warning(
                                "keymap",
                                format!("Missing ';' after property '{prop_name}'"),
                                Some(vt.span),
                            ));
                            prop_end = vt.span.start;
                            break;
                        }
                        let t = self.next().cloned().unwrap();
                        value_span = Some(match value_span {
                            Some(s) => Span::new(s.start, t.span.end),
                            None => t.span,
                        });
                        prop_end = t.span.end;
                        prop_tokens.push(t);
                    }
                } else if matches!(self.peek().map(|t| &t.kind), Some(TokenKind::Semicolon)) {
                    prop_end = self.next().unwrap().span.end;
                }

                properties.push(DtsProperty {
                    name: prop_name,
                    tokens: prop_tokens,
                    value_span,
                    span: Span::new(prop_start, prop_end),
                });
                continue;
            }

            // Skip unexpected token to avoid infinite loop
            self.next();
        }

        self.diagnostics.push(Diagnostic::error(
            "keymap",
            format!("Unclosed node '{name}'"),
            Some(Span::new(start, close_brace)),
        ));
        None
    }
}
