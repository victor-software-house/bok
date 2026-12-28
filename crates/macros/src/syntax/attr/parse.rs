//! Single-assignment spanned attribute slot [`AttrSlot`] and lexical token
//! parsers shared across generated grammars.

use proc_macro2::Span;
use syn::ext::IdentExt;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
use syn::parenthesized;
use syn::parse::{Parse, ParseStream};
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
use syn::parse_str;
use syn::punctuated::Punctuated;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
use syn::token::Paren;
use syn::{Attribute, Ident, LitStr, Result, Token};

#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
use crate::config::reader::{is_valid_prefix, is_valid_suffix};
use crate::error::MacroError;

/// Single-assignment spanned slot replacing parallel `*Spans` structs.
#[derive(Clone)]
pub(crate) struct AttrSlot<T>(Option<(T, Span)>);

impl<T> Default for AttrSlot<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> AttrSlot<T> {
    /// Stores `entry` if unset, or returns [`MacroError::DuplicateOption`].
    pub(crate) fn set(&mut self, entry: T, span: Span, group: &'static str) -> Result<()> {
        if self.0.is_some() {
            return Err(MacroError::DuplicateOption { group, span }.into());
        }
        self.0 = Some((entry, span));
        Ok(())
    }

    /// Borrows the stored entry when present.
    pub(crate) fn get(&self) -> Option<&T> {
        self.0.as_ref().map(|(entry, _)| entry)
    }

    /// Returns the source span when present.
    #[cfg(any(
        feature = "with",
        feature = "getter",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml",
        feature = "partial"
    ))]
    pub(crate) fn span(&self) -> Option<Span> {
        self.0.as_ref().map(|(_, span)| *span)
    }

    /// Returns `true` when the slot has been assigned.
    #[cfg(any(
        feature = "with",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml",
        feature = "partial"
    ))]
    pub(crate) fn is_set(&self) -> bool {
        self.0.is_some()
    }

    /// Returns both the borrowed entry and its span when present.
    #[cfg(any(
        feature = "with",
        feature = "builder",
        feature = "enum-str",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    pub(crate) fn pair(&self) -> Option<(&T, Span)> {
        self.0.as_ref().map(|(entry, span)| (entry, *span))
    }
}

impl<T: Copy> AttrSlot<T> {
    /// Copies the stored entry when present.
    #[cfg(any(
        feature = "with",
        feature = "builder",
        feature = "enum-str",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    pub(crate) fn copied(&self) -> Option<T> {
        self.0.map(|(entry, _)| entry)
    }

    /// Returns the stored entry or `fallback`.
    #[cfg(any(
        feature = "with",
        feature = "getter",
        feature = "builder",
        feature = "enum-str",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    pub(crate) fn unwrap_or(&self, fallback: T) -> T {
        self.0.map_or(fallback, |(entry, _)| entry)
    }
}

impl AttrSlot<()> {
    /// Records a unit flag once, rejecting duplicates.
    #[cfg(any(
        feature = "with",
        feature = "getter",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml",
        feature = "partial"
    ))]
    pub(crate) fn set_flag(&mut self, span: Span, group: &'static str) -> Result<()> {
        self.set((), span, group)
    }
}

/// Parses every `#[bok(...)]` attribute on an item or field into typed AST
/// entries `T`.
pub(crate) fn parse_bok_attrs<T: Parse>(attrs: &[Attribute]) -> Result<Vec<T>> {
    let mut out = Vec::new();
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("bok")) {
        let parsed = attr.parse_args_with(Punctuated::<T, Token![,]>::parse_terminated)?;
        out.extend(parsed);
    }
    Ok(out)
}

/// Parses a single keyword token (including Rust keywords like `const`, `ref`,
/// `mut`, `crate`, `default`).
pub(crate) fn parse_kw(input: ParseStream<'_>) -> Result<Ident> {
    input.call(Ident::parse_any)
}

/// Parses `= <T>` for syntax nodes such as `Visibility`, `Path`, or `Type`.
pub(crate) fn parse_eq<T: Parse>(input: ParseStream<'_>) -> Result<T> {
    input.parse::<Token![=]>()?;
    input.parse()
}

/// Parses a parenthesized comma-separated list `(T, T, ...)`.
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) fn parse_scope_list<T: Parse>(input: ParseStream<'_>) -> Result<Vec<T>> {
    let content;
    parenthesized!(content in input);
    let entries = Punctuated::<T, Token![,]>::parse_terminated(&content)?;
    Ok(entries.into_iter().collect())
}

/// Parses an optional parenthesized comma-separated list `(T, T, ...)`,
/// returning an empty vector for bare field markers like `#[bok(getter)]`.
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) fn parse_optional_scope_list<T: Parse>(input: ParseStream<'_>) -> Result<Vec<T>> {
    if !input.peek(Paren) {
        return Ok(Vec::new());
    }
    parse_scope_list(input)
}

/// Parses `= "ident"` and validates it as a Rust identifier.
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) fn parse_ident_lit(input: ParseStream<'_>, name: &'static str) -> Result<Ident> {
    input.parse::<Token![=]>()?;
    let lit: LitStr = input.parse()?;
    parse_str(&lit.value()).map_err(|err| {
        MacroError::InvalidUsage {
            message: format!("`{name}` must be a valid Rust identifier: {err}"),
            help: None,
            span: lit.span(),
        }
        .into()
    })
}

/// Parses `= "text"` and rejects empty strings.
pub(crate) fn parse_non_empty_str(
    input: ParseStream<'_>,
    name: &'static str,
) -> Result<(String, Span)> {
    input.parse::<Token![=]>()?;
    let lit: LitStr = input.parse()?;
    let text = lit.value();
    if text.is_empty() {
        return Err(MacroError::InvalidAffix {
            option: name,
            reason: "must not be empty",
            help: None,
            span: lit.span(),
        }
        .into());
    }
    Ok((text, lit.span()))
}

/// Parses `("a", "b", ...)` and rejects empty lists or empty string literals.
#[cfg(feature = "enum-str")]
pub(crate) fn parse_non_empty_str_list(
    input: ParseStream<'_>,
    name: &'static str,
) -> Result<Vec<(String, Span)>> {
    let content;
    let paren = parenthesized!(content in input);
    let entries = Punctuated::<LitStr, Token![,]>::parse_terminated(&content)?;
    if entries.is_empty() {
        return Err(MacroError::InvalidUsage {
            message: format!("`{name}(...)` requires at least one non-empty string literal"),
            help: None,
            span: paren.span.join(),
        }
        .into());
    }
    let mut out = Vec::with_capacity(entries.len());
    for lit in entries {
        let text = lit.value();
        if text.is_empty() {
            return Err(MacroError::InvalidAffix {
                option: name,
                reason: "must not be empty",
                help: None,
                span: lit.span(),
            }
            .into());
        }
        out.push((text, lit.span()));
    }
    Ok(out)
}

/// Parses `= "stem"` for `rename` / `each` / `getter = "..."`.
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) fn parse_ident_stem(
    input: ParseStream<'_>,
    name: &'static str,
) -> Result<(String, Span)> {
    input.parse::<Token![=]>()?;
    let lit: LitStr = input.parse()?;
    let raw = lit.value();
    let stem = raw.strip_prefix("r#").unwrap_or(&raw);
    if stem.is_empty() || !is_valid_prefix(stem) {
        return Err(MacroError::InvalidAffix {
            option: name,
            reason: "must be a non-empty valid Rust identifier stem",
            help: None,
            span: lit.span(),
        }
        .into());
    }
    Ok((stem.to_owned(), lit.span()))
}

/// Parses `= "prefix"` and rejects empty or invalid Rust identifier prefixes.
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) fn parse_prefix_lit(
    input: ParseStream<'_>,
    option: &'static str,
    disable_hint: &'static str,
) -> Result<String> {
    input.parse::<Token![=]>()?;
    let lit: LitStr = input.parse()?;
    let text = lit.value();
    if text.is_empty() {
        return Err(MacroError::InvalidAffix {
            option,
            reason: "empty string is not allowed",
            help: Some(disable_hint),
            span: lit.span(),
        }
        .into());
    }
    if !is_valid_prefix(&text) {
        return Err(MacroError::InvalidAffix {
            option,
            reason: "must be a valid Rust identifier prefix",
            help: None,
            span: lit.span(),
        }
        .into());
    }
    Ok(text)
}

/// Parses `= "suffix"` and rejects empty or invalid Rust identifier suffixes.
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) fn parse_suffix_lit(input: ParseStream<'_>) -> Result<String> {
    input.parse::<Token![=]>()?;
    let lit: LitStr = input.parse()?;
    let text = lit.value();
    if text.is_empty() {
        return Err(MacroError::InvalidAffix {
            option: "suffix",
            reason: "empty string is not allowed",
            help: Some("use `no_suffix` to omit the suffix"),
            span: lit.span(),
        }
        .into());
    }
    if !is_valid_suffix(&text) {
        return Err(MacroError::InvalidAffix {
            option: "suffix",
            reason: "must be a valid Rust identifier suffix",
            help: None,
            span: lit.span(),
        }
        .into());
    }
    Ok(text)
}
