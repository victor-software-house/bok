//! Structured `#![no_std]` error type for `#[derive(bok::EnumStr)]`.
//!
//! [`ParseEnumError`] stores metadata instead of pre-built English text.
//! Default `Display` delegates to [`DefaultEnumFormatter`].
//! Use [`ParseEnumError::display_with`] with [`UserEnumFormatter`] or a custom
//! [`ParseEnumFormatter`] for i18n.

use core::error::Error;
use core::fmt::{self, Debug, Write};
use core::str::from_utf8;

const INPUT_PREVIEW_CAP: usize = 48;
const MAX_EDIT_LEN: usize = INPUT_PREVIEW_CAP;

/// Why an input failed to parse as an `EnumStr` variant.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParseEnumReason {
    /// Input was empty (`""`).
    EmptyInput,
    /// Input did not match any canonical variant name or alias.
    UnknownVariant,
}

impl ParseEnumReason {
    /// Returns the stable machine-readable key for logs and i18n catalogs.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::EmptyInput => "bok.enum_str.empty_input",
            Self::UnknownVariant => "bok.enum_str.unknown_variant",
        }
    }
}

/// Whether enum parsing matched ASCII case-sensitively or case-insensitively.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CaseSensitivity {
    /// Exact byte-for-byte matching.
    #[default]
    Sensitive,
    /// ASCII case-insensitive matching.
    Insensitive,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct InputPreview {
    bytes: [u8; INPUT_PREVIEW_CAP],
    len: u8,
    present: bool,
    truncated: bool,
}

impl InputPreview {
    const EMPTY: Self = Self {
        bytes: [0; INPUT_PREVIEW_CAP],
        len: 0,
        present: false,
        truncated: false,
    };

    fn from_str(input: &str) -> Self {
        let mut preview = Self {
            bytes: [0; INPUT_PREVIEW_CAP],
            len: 0,
            present: true,
            truncated: false,
        };
        let mut written = 0_usize;
        for ch in input.chars() {
            let mut buf = [0_u8; 4];
            let encoded = ch.encode_utf8(&mut buf).as_bytes();
            let next = written.saturating_add(encoded.len());
            if next > INPUT_PREVIEW_CAP {
                preview.truncated = true;
                break;
            }
            if let Some(slot) = preview.bytes.get_mut(written..next) {
                slot.copy_from_slice(encoded);
                written = next;
            } else {
                preview.truncated = true;
                break;
            }
        }
        preview.len = u8::try_from(written).unwrap_or(u8::MAX);
        preview
    }

    fn as_str(&self) -> Option<&str> {
        if !self.present {
            return None;
        }
        let end = usize::from(self.len);
        let slice = self.bytes.get(..end)?;
        from_utf8(slice).ok()
    }
}

impl Debug for InputPreview {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Debug::fmt(&self.as_str(), f)
    }
}

/// Returned by `FromStr` when an input matches no `EnumStr` variant.
///
/// Stores static metadata and a short inline preview of the bad input.
/// It stays `Copy` and works in `#![no_std]` builds with zero allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ParseEnumError {
    enum_name: &'static str,
    expected: &'static [&'static str],
    input: InputPreview,
    reason: ParseEnumReason,
    case_sensitivity: CaseSensitivity,
}

impl ParseEnumError {
    /// Builds a parse error for `enum_name` listing its canonical variant
    /// names.
    #[must_use]
    pub const fn new(enum_name: &'static str, expected: &'static [&'static str]) -> Self {
        Self {
            enum_name,
            expected,
            input: InputPreview::EMPTY,
            reason: ParseEnumReason::UnknownVariant,
            case_sensitivity: CaseSensitivity::Sensitive,
        }
    }

    /// Builds a parse error carrying a bounded preview of the rejected `input`.
    #[must_use]
    pub fn for_input(
        enum_name: &'static str,
        input: &str,
        expected: &'static [&'static str],
        case_sensitivity: CaseSensitivity,
    ) -> Self {
        let reason = if input.is_empty() {
            ParseEnumReason::EmptyInput
        } else {
            ParseEnumReason::UnknownVariant
        };
        Self {
            enum_name,
            expected,
            input: InputPreview::from_str(input),
            reason,
            case_sensitivity,
        }
    }

    /// Returns the structured reason parsing failed.
    #[must_use]
    pub const fn reason(self) -> ParseEnumReason {
        self.reason
    }

    /// Returns the stable machine-readable key for logs and i18n catalogs.
    #[must_use]
    pub const fn code(self) -> &'static str {
        self.reason.code()
    }

    /// Returns the Rust name of the enum that failed to parse.
    #[must_use]
    pub const fn enum_name(self) -> &'static str {
        self.enum_name
    }

    /// Returns the bounded preview of the rejected input, if captured.
    #[must_use]
    pub fn input(&self) -> Option<&str> {
        self.input.as_str()
    }

    /// Returns `true` when the captured input preview was truncated to fit
    /// inline storage.
    #[must_use]
    pub const fn input_truncated(self) -> bool {
        self.input.truncated
    }

    /// Returns the canonical string names accepted by this enum.
    #[must_use]
    pub const fn expected(self) -> &'static [&'static str] {
        self.expected
    }

    /// Returns whether matching was ASCII case-sensitive or case-insensitive.
    #[must_use]
    pub const fn case_sensitivity(self) -> CaseSensitivity {
        self.case_sensitivity
    }

    /// Returns the closest canonical variant name when the rejected input looks
    /// like a small typo, or `None` when no candidate is close enough.
    #[must_use]
    pub fn suggestion(&self) -> Option<&'static str> {
        let input = self.input()?;
        if self.input.truncated || input.is_empty() {
            return None;
        }
        closest_candidate(input, self.expected)
    }

    /// Returns a display adapter that renders the rejected input quoted with
    /// terminal control characters escaped.
    #[must_use]
    pub fn sanitized_input(&self) -> Option<SanitizedInput<'_>> {
        self.input().map(|text| SanitizedInput {
            text,
            truncated: self.input.truncated,
        })
    }

    /// Returns a [`fmt::Display`] wrapper that renders this error with
    /// `formatter` instead of [`DefaultEnumFormatter`].
    #[must_use]
    pub const fn display_with<'a, F: ParseEnumFormatter + ?Sized>(
        &'a self,
        formatter: &'a F,
    ) -> FormattedParseEnumError<'a, F> {
        FormattedParseEnumError {
            error: self,
            formatter,
        }
    }
}

impl fmt::Display for ParseEnumError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        DefaultEnumFormatter.fmt_error(self, f)
    }
}

impl Error for ParseEnumError {}

/// Display adapter that quotes an untrusted input string and escapes control
/// characters so error output stays safe for terminals and structured logs.
#[derive(Clone, Copy, Debug)]
pub struct SanitizedInput<'a> {
    text: &'a str,
    truncated: bool,
}

impl fmt::Display for SanitizedInput<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_char('"')?;
        for ch in self.text.chars() {
            if is_invisible_format_char(ch) {
                write!(f, "{}", ch.escape_unicode())?;
            } else if ch.is_control() || ch == '"' || ch == '\\' {
                write!(f, "{}", ch.escape_debug())?;
            } else {
                f.write_char(ch)?;
            }
        }
        if self.truncated {
            f.write_str("...")?;
        }
        f.write_char('"')
    }
}

const fn is_invisible_format_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// Deferred message formatter for [`ParseEnumError`].
///
/// Implement this trait for i18n or custom wording.
/// Read the fields on `error` instead of calling `Display` on `error`.
pub trait ParseEnumFormatter {
    /// Writes a formatted message for `error` into `f`.
    ///
    /// # Errors
    ///
    /// Returns any [`fmt::Error`] produced by `f`.
    fn fmt_error(&self, error: &ParseEnumError, f: &mut fmt::Formatter<'_>) -> fmt::Result;
}

/// Developer-oriented default formatter used by `ParseEnumError`'s `Display`
/// implementation.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultEnumFormatter;

impl ParseEnumFormatter for DefaultEnumFormatter {
    fn fmt_error(&self, error: &ParseEnumError, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid {}", error.enum_name())?;
        if let Some(input) = error.sanitized_input() {
            write!(f, " {input}")?;
        }
        if let Some(suggestion) = error.suggestion() {
            write!(f, "; did you mean `{suggestion}`?")?;
        }
        write_expected_list(error.expected(), f)
    }
}

/// End-user formatter that omits internal Rust enum type names while keeping
/// sanitized input, typo suggestions, and allowed values.
#[derive(Clone, Copy, Debug, Default)]
pub struct UserEnumFormatter;

impl ParseEnumFormatter for UserEnumFormatter {
    fn fmt_error(&self, error: &ParseEnumError, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match error.sanitized_input() {
            Some(input) => write!(f, "unknown value {input}")?,
            None => f.write_str("unknown value")?,
        }
        if let Some(suggestion) = error.suggestion() {
            write!(f, r#"; did you mean "{suggestion}"?"#)?;
        }
        write_expected_list(error.expected(), f)
    }
}

/// Display wrapper returned by [`ParseEnumError::display_with`].
#[derive(Debug)]
pub struct FormattedParseEnumError<'a, F: ParseEnumFormatter + ?Sized> {
    error: &'a ParseEnumError,
    formatter: &'a F,
}

impl<F: ParseEnumFormatter + ?Sized> fmt::Display for FormattedParseEnumError<'_, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.formatter.fmt_error(self.error, f)
    }
}

fn write_expected_list(expected: &[&str], f: &mut fmt::Formatter<'_>) -> fmt::Result {
    if let Some((first, rest)) = expected.split_first() {
        write!(f, "; expected one of: {first}")?;
        for name in rest {
            write!(f, ", {name}")?;
        }
    }
    Ok(())
}

fn closest_candidate(input: &str, candidates: &'static [&'static str]) -> Option<&'static str> {
    let mut best: Option<(&'static str, u8)> = None;
    for &candidate in candidates {
        let Some(distance) = bounded_osa_distance(input, candidate) else {
            continue;
        };
        let max_len = input.chars().count().max(candidate.chars().count());
        let threshold = if max_len <= 4 { 1_u8 } else { 2_u8 };
        if distance <= threshold && best.is_none_or(|(_, prev)| distance < prev) {
            best = Some((candidate, distance));
        }
    }
    best.map(|(candidate, _)| candidate)
}

fn bounded_osa_distance(left: &str, right: &str) -> Option<u8> {
    let mut a = ['\0'; MAX_EDIT_LEN];
    let mut b = ['\0'; MAX_EDIT_LEN];
    let len_a = fill_ascii_lower(left, &mut a)?;
    let len_b = fill_ascii_lower(right, &mut b)?;

    let mut prev_prev = [0_u8; MAX_EDIT_LEN + 1];
    let mut prev = [0_u8; MAX_EDIT_LEN + 1];
    let mut curr = [0_u8; MAX_EDIT_LEN + 1];

    for (col, slot) in prev.iter_mut().enumerate().take(len_b.saturating_add(1)) {
        *slot = u8::try_from(col).unwrap_or(u8::MAX);
    }

    for row in 1..=len_a {
        if let Some(slot) = curr.first_mut() {
            *slot = u8::try_from(row).unwrap_or(u8::MAX);
        }
        let a_cur = a.get(row.saturating_sub(1)).copied().unwrap_or('\0');
        let a_prev = row
            .checked_sub(2)
            .and_then(|idx| a.get(idx).copied())
            .unwrap_or('\0');

        for col in 1..=len_b {
            let b_cur = b.get(col.saturating_sub(1)).copied().unwrap_or('\0');
            let b_prev = col
                .checked_sub(2)
                .and_then(|idx| b.get(idx).copied())
                .unwrap_or('\0');

            let sub_cost = u8::from(a_cur != b_cur);
            let deletion = prev.get(col).copied().unwrap_or(u8::MAX).saturating_add(1);
            let insertion = curr
                .get(col.saturating_sub(1))
                .copied()
                .unwrap_or(u8::MAX)
                .saturating_add(1);
            let substitution = prev
                .get(col.saturating_sub(1))
                .copied()
                .unwrap_or(u8::MAX)
                .saturating_add(sub_cost);
            let mut cost = deletion.min(insertion).min(substitution);

            if row > 1 && col > 1 && a_cur == b_prev && a_prev == b_cur {
                let transpose = prev_prev
                    .get(col.saturating_sub(2))
                    .copied()
                    .unwrap_or(u8::MAX)
                    .saturating_add(1);
                cost = cost.min(transpose);
            }
            if let Some(slot) = curr.get_mut(col) {
                *slot = cost;
            }
        }
        prev_prev = prev;
        prev = curr;
    }

    prev.get(len_b).copied()
}

fn fill_ascii_lower(text: &str, out: &mut [char; MAX_EDIT_LEN]) -> Option<usize> {
    let mut count = 0_usize;
    for ch in text.chars() {
        let slot = out.get_mut(count)?;
        *slot = ch.to_ascii_lowercase();
        count = count.saturating_add(1);
    }
    Some(count)
}

#[cfg(test)]
mod tests;
