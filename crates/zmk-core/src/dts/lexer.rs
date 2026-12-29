//! Span-preserving tokenizer for ZMK Devicetree (`.keymap` / `.dtsi`) files.

use crate::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    // Structural punctuation
    Slash,
    LBrace,
    RBrace,
    Semicolon,
    Equals,
    LAngle,
    RAngle,
    Comma,
    Colon,
    // Atoms
    Phandle(String),   // &kp (without leading '&')
    StringLit(String), // unquoted string content
    ParenExpr(String), // balanced "(...)" verbatim
    Ident(String),     // identifier or number token (may contain '-', '_', '.', '#')
    // Preprocessor & trivia (preserved with spans)
    Preprocessor(String), // full line starting with '#' (unless inside node prop like `#binding-cells`)
    LineComment,
    BlockComment,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl Token {
    pub fn is_trivia(&self) -> bool {
        matches!(
            self.kind,
            TokenKind::LineComment | TokenKind::BlockComment
        )
    }

    pub fn raw<'a>(&self, source: &'a str) -> &'a str {
        self.span.slice(source)
    }
}

/// Tokenizes a Devicetree source string, preserving byte spans for every token.
pub fn tokenize(source: &str) -> Vec<Token> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut at_line_start = true;
    let mut tokens = Vec::new();

    while i < len {
        let b = bytes[i];

        // Whitespace
        if b.is_ascii_whitespace() {
            if b == b'\n' {
                at_line_start = true;
            }
            i += 1;
            continue;
        }

        // Line comment
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            let start = i;
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            tokens.push(Token {
                kind: TokenKind::LineComment,
                span: Span::new(start, i),
            });
            continue;
        }

        // Block comment
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    at_line_start = true;
                }
                i += 1;
            }
            i = (i + 2).min(len);
            tokens.push(Token {
                kind: TokenKind::BlockComment,
                span: Span::new(start, i),
            });
            continue;
        }

        // Preprocessor directive at line start (distinguish `#include`/`#define` from DTS `#binding-cells`)
        if b == b'#' && at_line_start {
            let rest = &source[i..];
            if is_preprocessor_directive(rest) {
                let start = i;
                while i < len {
                    if bytes[i] == b'\\' && i + 1 < len && bytes[i + 1] == b'\n' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == b'\n' {
                        break;
                    }
                    i += 1;
                }
                let text = source[start..i].to_string();
                tokens.push(Token {
                    kind: TokenKind::Preprocessor(text),
                    span: Span::new(start, i),
                });
                continue;
            }
        }

        at_line_start = false;

        // Single-char punctuation
        match b {
            b'/' => {
                tokens.push(Token {
                    kind: TokenKind::Slash,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            b'{' => {
                tokens.push(Token {
                    kind: TokenKind::LBrace,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            b'}' => {
                tokens.push(Token {
                    kind: TokenKind::RBrace,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            b';' => {
                tokens.push(Token {
                    kind: TokenKind::Semicolon,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            b'=' => {
                tokens.push(Token {
                    kind: TokenKind::Equals,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            b'<' => {
                tokens.push(Token {
                    kind: TokenKind::LAngle,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            b'>' => {
                tokens.push(Token {
                    kind: TokenKind::RAngle,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            b',' => {
                tokens.push(Token {
                    kind: TokenKind::Comma,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            b':' => {
                tokens.push(Token {
                    kind: TokenKind::Colon,
                    span: Span::new(i, i + 1),
                });
                i += 1;
            }
            b'&' => {
                let start = i;
                i += 1;
                while i < len && is_ident_char(bytes[i]) {
                    i += 1;
                }
                let name = source[start + 1..i].to_string();
                tokens.push(Token {
                    kind: TokenKind::Phandle(name),
                    span: Span::new(start, i),
                });
            }
            b'"' => {
                let start = i;
                i += 1;
                let mut content = String::new();
                while i < len && bytes[i] != b'"' {
                    if bytes[i] == b'\\' && i + 1 < len {
                        content.push(bytes[i + 1] as char);
                        i += 2;
                    } else {
                        let ch = source[i..].chars().next().unwrap_or('\0');
                        content.push(ch);
                        i += ch.len_utf8();
                    }
                }
                if i < len && bytes[i] == b'"' {
                    i += 1;
                }
                tokens.push(Token {
                    kind: TokenKind::StringLit(content),
                    span: Span::new(start, i),
                });
            }
            b'(' => {
                let start = i;
                let mut depth = 0usize;
                while i < len {
                    match bytes[i] {
                        b'(' => depth += 1,
                        b')' => {
                            depth = depth.saturating_sub(1);
                            if depth == 0 {
                                i += 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                    i += 1;
                }
                tokens.push(Token {
                    kind: TokenKind::ParenExpr(source[start..i].to_string()),
                    span: Span::new(start, i),
                });
            }
            _ => {
                let start = i;
                // Consume identifier/number including optional trailing balanced paren call like `LS(TAB)` or `RC(0,1)`
                while i < len && is_ident_char(bytes[i]) {
                    i += 1;
                }
                if i < len && bytes[i] == b'(' {
                    let mut depth = 0usize;
                    while i < len {
                        match bytes[i] {
                            b'(' => depth += 1,
                            b')' => {
                                depth = depth.saturating_sub(1);
                                if depth == 0 {
                                    i += 1;
                                    break;
                                }
                            }
                            _ => {}
                        }
                        i += 1;
                    }
                }
                if i == start {
                    // Advance past any unexpected UTF-8 char to guarantee forward progress.
                    let ch = source[i..].chars().next().unwrap_or('\0');
                    i += ch.len_utf8();
                }
                tokens.push(Token {
                    kind: TokenKind::Ident(source[start..i].to_string()),
                    span: Span::new(start, i),
                });
            }
        }
    }

    tokens
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b'#' | b'@' | b'+' | b'|' | b'~')
}

fn is_preprocessor_directive(rest: &str) -> bool {
    const DIRECTIVES: &[&str] = &[
        "#include", "#define", "#undef", "#ifdef", "#ifndef", "#if", "#elif", "#else", "#endif",
        "#pragma", "#error", "#warning",
    ];
    for d in DIRECTIVES {
        if let Some(after) = rest.strip_prefix(d)
            && (after.is_empty()
                || after.starts_with(char::is_whitespace)
                || after.starts_with('<')
                || after.starts_with('"')
                || after.starts_with('('))
        {
            return true;
        }
    }
    false
}
