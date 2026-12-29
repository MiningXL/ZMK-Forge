//! Lossless span-preserving Devicetree (`.keymap`) lexer, parser, domain model, and patcher.

pub mod lexer;
pub mod model;
pub mod parser;
pub mod patcher;

pub use model::{
    Binding, Combo, ConditionalLayer, CustomBehavior, CustomBehaviorKind, DefineSymbol, KeymapDoc,
    Layer, MacroDef,
};
pub use parser::parse_keymap;
pub use patcher::{PatchError, TextPatch, apply_patches, generate_keymap};
