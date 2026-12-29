//! Core library for ZMK Forge: lossless Devicetree (`.keymap`) parsing & patching,
//! Kconfig (`.conf`) editing, `build.yaml` target matrices, multi-source physical
//! layout resolution, keycode/behavior catalogs, and static repository validation.

pub mod build_yaml;
pub mod dts;
pub mod kconfig;
pub mod keycodes;
pub mod layout;
pub mod validation;
pub mod workspace;

use serde::{Deserialize, Serialize};

/// Half-open byte span `[start, end)` inside a UTF-8 source string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    pub const fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }

    pub const fn is_empty(&self) -> bool {
        self.end <= self.start
    }

    pub fn slice<'a>(&self, source: &'a str) -> &'a str {
        let start = self.start.min(source.len());
        let end = self.end.min(source.len()).max(start);
        &source[start..end]
    }
}

/// Diagnostic severity for parse and validation messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Info,
}

/// A structured parse or validation diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: DiagnosticSeverity,
    pub message: String,
    pub span: Option<Span>,
    pub location: String,
}

impl Diagnostic {
    pub fn error(
        location: impl Into<String>,
        message: impl Into<String>,
        span: Option<Span>,
    ) -> Self {
        Self {
            severity: DiagnosticSeverity::Error,
            message: message.into(),
            span,
            location: location.into(),
        }
    }

    pub fn warning(
        location: impl Into<String>,
        message: impl Into<String>,
        span: Option<Span>,
    ) -> Self {
        Self {
            severity: DiagnosticSeverity::Warning,
            message: message.into(),
            span,
            location: location.into(),
        }
    }
}
