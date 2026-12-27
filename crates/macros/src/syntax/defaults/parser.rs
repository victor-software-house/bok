//! Minimal zero-dependency parser for the bundled `src/assets/defaults.toml`.
//!
//! Supports `[section]` tables, `key = "value"` strings, `key = ["a", "b"]`
//! string arrays, and nested `[str, str, int]` arrays used by `[durations]`.

use std::collections::BTreeMap;
use std::iter::Peekable;
use std::str::Chars;

/// Parsed node stored in [`StaticToml`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum TomlAtom {
    Str(String),
    Int(u64),
    Array(Vec<Self>),
}

impl TomlAtom {
    pub(super) fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(text) => Some(text.as_str()),
            Self::Int(_) | Self::Array(_) => None,
        }
    }

    #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
    pub(super) fn as_int(&self) -> Option<u64> {
        match self {
            Self::Int(num) => Some(*num),
            Self::Str(_) | Self::Array(_) => None,
        }
    }

    pub(super) fn as_array(&self) -> Option<&[Self]> {
        match self {
            Self::Array(items) => Some(items.as_slice()),
            Self::Str(_) | Self::Int(_) => None,
        }
    }
}

/// Parsed `[section] -> (key -> atom)` map from `src/assets/defaults.toml`.
pub(super) type StaticToml = BTreeMap<String, BTreeMap<String, TomlAtom>>;

/// Parses the bundled static TOML subset without any external crate.
pub(super) fn parse_static_toml(input: &str) -> Option<StaticToml> {
    let mut cursor = Cursor::new(input);
    let mut sections: StaticToml = BTreeMap::new();
    let mut current_section = String::new();

    loop {
        cursor.skip_ws_and_comments();
        let Some(ch) = cursor.peek() else {
            break;
        };
        if ch == '[' {
            cursor.bump();
            let header = cursor.read_bare_key()?;
            cursor.expect_char(']')?;
            current_section = header;
            sections.entry(current_section.clone()).or_default();
        } else {
            let key = cursor.read_bare_key()?;
            cursor.skip_inline_ws();
            cursor.expect_char('=')?;
            cursor.skip_inline_ws();
            let atom = cursor.read_atom()?;
            sections
                .entry(current_section.clone())
                .or_default()
                .insert(key, atom);
        }
    }
    Some(sections)
}

struct Cursor<'a> {
    chars: Peekable<Chars<'a>>,
}

impl<'a> Cursor<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            chars: input.chars().peekable(),
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.chars.peek().copied()
    }

    fn bump(&mut self) -> Option<char> {
        self.chars.next()
    }

    fn expect_char(&mut self, expected: char) -> Option<()> {
        (self.bump() == Some(expected)).then_some(())
    }

    fn skip_inline_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t')) {
            self.bump();
        }
    }

    fn skip_ws_and_comments(&mut self) {
        loop {
            while matches!(self.peek(), Some(ch) if ch.is_ascii_whitespace()) {
                self.bump();
            }
            if self.peek() == Some('#') {
                while let Some(ch) = self.bump() {
                    if ch == '\n' {
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }

    fn read_bare_key(&mut self) -> Option<String> {
        let mut out = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
                out.push(ch);
                self.bump();
            } else {
                break;
            }
        }
        (!out.is_empty()).then_some(out)
    }

    fn read_atom(&mut self) -> Option<TomlAtom> {
        match self.peek()? {
            '"' => self.read_string().map(TomlAtom::Str),
            '[' => self.read_array().map(TomlAtom::Array),
            ch if ch.is_ascii_digit() => self.read_int().map(TomlAtom::Int),
            _ => None,
        }
    }

    fn read_string(&mut self) -> Option<String> {
        self.expect_char('"')?;
        let mut out = String::new();
        while let Some(ch) = self.bump() {
            match ch {
                '"' => return Some(out),
                '\\' => {
                    let escaped = match self.bump()? {
                        '"' => '"',
                        '\\' => '\\',
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        _ => return None,
                    };
                    out.push(escaped);
                }
                other => out.push(other),
            }
        }
        None
    }

    fn read_int(&mut self) -> Option<u64> {
        let mut digits = String::new();
        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() {
                digits.push(ch);
                self.bump();
            } else if ch == '_' {
                self.bump();
            } else {
                break;
            }
        }
        digits.parse().ok()
    }

    fn read_array(&mut self) -> Option<Vec<TomlAtom>> {
        self.expect_char('[')?;
        let mut items = Vec::new();
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some(']') {
                self.bump();
                return Some(items);
            }
            items.push(self.read_atom()?);
            self.skip_ws_and_comments();
            match self.peek() {
                Some(',') => {
                    self.bump();
                }
                Some(']') => {
                    self.bump();
                    return Some(items);
                }
                _ => return None,
            }
        }
    }
}
