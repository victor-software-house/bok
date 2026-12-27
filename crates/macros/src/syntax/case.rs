//! Word split and case tools for names.

use std::mem;

#[derive(Clone, Copy)]
enum CharClass {
    Upper,
    Lower,
    Digit,
}

impl CharClass {
    const fn of(ch: char) -> Self {
        match ch {
            'A'..='Z' => Self::Upper,
            '0'..='9' => Self::Digit,
            _ => Self::Lower,
        }
    }
}

/// Splits a name into lowercase words (`HTTPClient` -> `["http", "client"]`).
pub(crate) fn split_words(ident: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut prev: Option<CharClass> = None;
    let mut chars = ident.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '_' {
            if !current.is_empty() {
                words.push(mem::take(&mut current));
            }
            prev = None;
            continue;
        }
        let next_is_lower = chars.peek().is_some_and(char::is_ascii_lowercase);
        let class = CharClass::of(ch);
        if matches!(class, CharClass::Upper) {
            let starts_new_word = match prev {
                Some(CharClass::Lower | CharClass::Digit) => true,
                Some(CharClass::Upper) => next_is_lower,
                None => false,
            };
            if starts_new_word && !current.is_empty() {
                words.push(mem::take(&mut current));
            }
        }
        current.push(ch.to_ascii_lowercase());
        prev = Some(class);
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

/// Uppercases the first ASCII letter of `word`.
#[cfg(any(feature = "enum-str", feature = "builder"))]
pub(crate) fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = String::with_capacity(word.len());
    out.push(first.to_ascii_uppercase());
    out.extend(chars);
    out
}

/// Turns a name into `snake_case`.
#[cfg(any(
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) fn to_snake_case(ident: &str) -> String {
    split_words(ident).join("_")
}

/// Turns a name into `SCREAMING_SNAKE_CASE`.
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
pub(crate) fn to_screaming_snake_case(ident: &str) -> String {
    split_words(ident).join("_").to_ascii_uppercase()
}

/// Turns a name into `PascalCase`.
#[cfg(feature = "builder")]
pub(crate) fn to_pascal_case(ident: &str) -> String {
    split_words(ident)
        .iter()
        .map(|word| capitalize(word))
        .collect()
}
