//! Lightweight line tokenizer for code preview (zero heavy dependencies).

/// Syntax token kind used by preview UI to colour spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenKind {
    Plain,
    Keyword,
    StringLit,
    Comment,
    Number,
}

/// A single borrowed span inside a line (byte ranges into the source line).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub start: usize,
    pub end: usize,
}

/// Language hint inferred from file extension.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Plain,
    Rust,
    JavaScript,
    Python,
    Shell,
    Json,
    Toml,
    Markdown,
}

impl Language {
    pub fn from_extension(ext: &str) -> Self {
        match ext.to_ascii_lowercase().as_str() {
            "rs" => Self::Rust,
            "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" => Self::JavaScript,
            "py" => Self::Python,
            "sh" | "bash" | "zsh" => Self::Shell,
            "json" => Self::Json,
            "toml" | "ini" => Self::Toml,
            "md" | "markdown" => Self::Markdown,
            _ => Self::Plain,
        }
    }

    fn is_keyword(self, word: &str) -> bool {
        match self {
            Self::Rust => matches!(
                word,
                "fn" | "let"
                    | "mut"
                    | "const"
                    | "pub"
                    | "struct"
                    | "enum"
                    | "impl"
                    | "trait"
                    | "use"
                    | "mod"
                    | "match"
                    | "if"
                    | "else"
                    | "for"
                    | "while"
                    | "loop"
                    | "return"
                    | "async"
                    | "await"
                    | "where"
                    | "type"
                    | "true"
                    | "false"
            ),
            Self::JavaScript => matches!(
                word,
                "function"
                    | "const"
                    | "let"
                    | "var"
                    | "return"
                    | "if"
                    | "else"
                    | "for"
                    | "while"
                    | "class"
                    | "import"
                    | "export"
                    | "from"
                    | "async"
                    | "await"
                    | "true"
                    | "false"
                    | "null"
                    | "undefined"
                    | "new"
            ),
            Self::Python => matches!(
                word,
                "def"
                    | "class"
                    | "return"
                    | "if"
                    | "elif"
                    | "else"
                    | "for"
                    | "while"
                    | "import"
                    | "from"
                    | "as"
                    | "with"
                    | "try"
                    | "except"
                    | "True"
                    | "False"
                    | "None"
                    | "and"
                    | "or"
                    | "not"
            ),
            Self::Shell => matches!(
                word,
                "if" | "then"
                    | "else"
                    | "fi"
                    | "for"
                    | "do"
                    | "done"
                    | "case"
                    | "esac"
                    | "while"
                    | "function"
                    | "export"
                    | "local"
                    | "return"
            ),
            Self::Json | Self::Toml => matches!(word, "true" | "false" | "null"),
            Self::Plain | Self::Markdown => false,
        }
    }

    fn line_comment_prefix(self) -> Option<&'static str> {
        match self {
            Self::Rust | Self::JavaScript => Some("//"),
            Self::Python | Self::Shell | Self::Toml => Some("#"),
            Self::Plain | Self::Json | Self::Markdown => None,
        }
    }
}

/// Tokenize a single line of text into contiguous, non-overlapping spans.
pub fn tokenize_line(line: &str, lang: Language) -> Vec<Token> {
    if lang == Language::Plain || line.is_empty() {
        return if line.is_empty() {
            Vec::new()
        } else {
            vec![Token {
                kind: TokenKind::Plain,
                start: 0,
                end: line.len(),
            }]
        };
    }

    let bytes = line.as_bytes();
    let comment_prefix = lang.line_comment_prefix();
    let mut tokens = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        if let Some(prefix) = comment_prefix
            && line[i..].starts_with(prefix)
        {
            tokens.push(Token {
                kind: TokenKind::Comment,
                start: i,
                end: line.len(),
            });
            break;
        }

        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            let quote = b;
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            tokens.push(Token {
                kind: TokenKind::StringLit,
                start,
                end: i,
            });
        } else if b.is_ascii_digit() {
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
            {
                i += 1;
            }
            tokens.push(Token {
                kind: TokenKind::Number,
                start,
                end: i,
            });
        } else if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let kind = if lang.is_keyword(&line[start..i]) {
                TokenKind::Keyword
            } else {
                TokenKind::Plain
            };
            tokens.push(Token {
                kind,
                start,
                end: i,
            });
        } else {
            let start = i;
            let ch_len = line[i..].chars().next().map_or(1, char::len_utf8);
            i += ch_len;
            if let Some(last) = tokens.last_mut()
                && last.kind == TokenKind::Plain
            {
                last.end = i;
            } else {
                tokens.push(Token {
                    kind: TokenKind::Plain,
                    start,
                    end: i,
                });
            }
        }
    }

    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_rust_line() {
        let line = r#"let x = 42; // answer"#;
        let tokens = tokenize_line(line, Language::Rust);
        assert_eq!(
            tokens[0],
            Token {
                kind: TokenKind::Keyword,
                start: 0,
                end: 3
            }
        );
        assert!(
            tokens
                .iter()
                .any(|t| t.kind == TokenKind::Number && &line[t.start..t.end] == "42")
        );
        assert_eq!(tokens.last().unwrap().kind, TokenKind::Comment);
    }

    #[test]
    fn tokenizes_strings_with_escapes() {
        let line = r#"const s = "a\"b";"#;
        let tokens = tokenize_line(line, Language::JavaScript);
        let s = tokens
            .iter()
            .find(|t| t.kind == TokenKind::StringLit)
            .unwrap();
        assert_eq!(&line[s.start..s.end], r#""a\"b""#);
    }
}
