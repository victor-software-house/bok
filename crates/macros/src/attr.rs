//! Shared `#[bok(...)]` options and helpers across derives.

#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
mod container;
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
mod field;

use proc_macro2::Span;
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
use quote::format_ident;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use syn::token::Paren;
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
use syn::{Attribute, Lit, Meta};
#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use syn::{Data, DeriveInput, Expr, Field, Fields, LitStr, Token, parse_str};
use syn::{Error, Ident, Result};

#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
pub(crate) use self::container::StructOptions;
#[cfg(feature = "builder")]
pub(crate) use self::field::DefaultFallback;
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
pub(crate) use self::field::FieldOptions;
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) use self::field::{FieldMode, IterMode};
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
use crate::defaults::MacroDefaults;
use crate::suggest;

/// Identifies which derive macro is reading shared `#[bok(...)]` options.
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeriveTarget {
    #[cfg(feature = "with")]
    With,
    #[cfg(feature = "getters")]
    Getters,
    #[cfg(feature = "builder")]
    Builder,
}

/// Controls whether fields default to `impl Into<T>` or take exact types.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum IntoPolicy {
    /// Use smart defaults (`String` and `PathBuf` accept `impl Into<T>`).
    #[default]
    Smart,
    /// Accept `impl Into<T>` for the target field(s).
    Into,
    /// Require the exact field type without `impl Into<T>`.
    Exact,
}

/// Controls whether `bool` fields emit zero-arg toggles or take a `bool`.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum BoolPolicy {
    /// Emit zero-arg flag toggles.
    #[default]
    Flag,
    /// Emit a single `bool` parameter setter.
    Param,
}

/// Controls how `#[derive(Getters)]` returns a field.
#[cfg(feature = "getters")]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum GetterReturn {
    /// Smart borrowed views and `Copy` primitives by value.
    #[default]
    Smart,
    /// Return the field by value (`Copy`).
    Copy,
    /// Return an exact shared reference (`&T`).
    Ref,
    /// Return `&<T as Deref>::Target`.
    Deref,
}

/// Controls whether `#[derive(Getters)]` also emits `<field>_mut(&mut self)`.
#[cfg(feature = "getters")]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum MutPolicy {
    #[default]
    ReadOnly,
    WithMut,
}

/// Controls the method name prefix.
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) enum PrefixPolicy {
    /// Use the derive's built-in default prefix.
    #[default]
    Default,
    /// Use an explicit custom prefix such as `set_` or `get_`.
    Custom(String),
    /// Emit bare method names with no prefix.
    None,
}

#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
impl PrefixPolicy {
    pub(crate) fn resolve<'a>(&'a self, default_prefix: &'a str) -> &'a str {
        match self {
            Self::Default => default_prefix,
            Self::Custom(prefix) => prefix.as_str(),
            Self::None => "",
        }
    }
}

/// Extracts named fields from a struct derive input with consistent
/// diagnostics.
#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) fn named_fields<'a>(
    input: &'a DeriveInput,
    derive_name: &str,
) -> Result<Vec<&'a Field>> {
    match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(named) => Ok(named.named.iter().collect()),
            Fields::Unnamed(_) => Err(Error::new(
                input.ident.span(),
                format!(
                    "`#[derive({derive_name})]` requires a struct with named fields; tuple structs are not supported"
                ),
            )),
            Fields::Unit => Err(Error::new(
                input.ident.span(),
                format!(
                    "`#[derive({derive_name})]` requires a struct with named fields; unit structs have no fields"
                ),
            )),
        },
        Data::Enum(_) => Err(Error::new(
            input.ident.span(),
            format!(
                "`#[derive({derive_name})]` only supports structs with named fields, not enums"
            ),
        )),
        Data::Union(_) => Err(Error::new(
            input.ident.span(),
            format!(
                "`#[derive({derive_name})]` only supports structs with named fields, not unions"
            ),
        )),
    }
}

/// Extracts the first non-empty rustdoc line from a field's `#[doc = "..."]`
/// attributes for synthesized method docs.
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
pub(crate) fn first_doc_line(attrs: &[Attribute]) -> Option<String> {
    attrs.iter().find_map(|attr| {
        if !attr.path().is_ident("doc") {
            return None;
        }
        let Meta::NameValue(meta) = &attr.meta else {
            return None;
        };
        let Expr::Lit(expr_lit) = &meta.value else {
            return None;
        };
        let Lit::Str(lit) = &expr_lit.lit else {
            return None;
        };
        let trimmed = lit.value().trim().to_owned();
        (!trimmed.is_empty()).then_some(trimmed)
    })
}

/// Strips a leading `r#` raw-identifier prefix so `r#type` formats cleanly.
#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) fn raw_stem(ident: &Ident) -> String {
    let text = ident.to_string();
    text.strip_prefix("r#").unwrap_or(&text).to_owned()
}

/// Builds a safe method ident from `prefix` and `stem`, rejecting reserved
/// non-raw identifiers when `prefix` is empty.
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
pub(crate) fn prefixed_ident(prefix: &str, stem: &str, span: Span) -> Result<Ident> {
    if prefix.is_empty() {
        if MacroDefaults::get().is_reserved_bare(stem) {
            return Err(Error::new(
                span,
                format!(
                    r#"cannot generate method `{stem}` without a prefix; add a prefix or `#[bok(rename = "...")]`"#
                ),
            ));
        }
        if parse_str::<Ident>(stem).is_ok() {
            Ok(Ident::new(stem, span))
        } else {
            Ok(Ident::new_raw(stem, span))
        }
    } else {
        Ok(format_ident!("{prefix}{stem}", span = span))
    }
}

/// Builds `///` rustdoc lines combining a summary with an optional field doc.
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
pub(crate) fn field_docs(
    stem: &str,
    doc_hint: Option<&str>,
    verb: &str,
    tail: &str,
) -> Vec<String> {
    let summary = if tail.is_empty() {
        format!(" {verb} `{stem}`.")
    } else {
        format!(" {verb} `{stem}` {tail}.")
    };
    match doc_hint {
        Some(hint) => vec![summary, String::new(), format!(" {hint}")],
        None => vec![summary],
    }
}

#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
pub(super) fn matches_with(target: DeriveTarget) -> bool {
    #[cfg(feature = "with")]
    {
        target == DeriveTarget::With
    }
    #[cfg(not(feature = "with"))]
    {
        let _ = target;
        false
    }
}

#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
pub(super) fn matches_getters(target: DeriveTarget) -> bool {
    #[cfg(feature = "getters")]
    {
        target == DeriveTarget::Getters
    }
    #[cfg(not(feature = "getters"))]
    {
        let _ = target;
        false
    }
}

#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
pub(super) fn matches_builder(target: DeriveTarget) -> bool {
    #[cfg(feature = "builder")]
    {
        target == DeriveTarget::Builder
    }
    #[cfg(not(feature = "builder"))]
    {
        let _ = target;
        false
    }
}

#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) fn skip_meta(meta: &ParseNestedMeta<'_>) -> Result<()> {
    match (meta.input.peek(Token![=]), meta.input.peek(Paren)) {
        (true, _) => {
            let _: Expr = meta.value()?.parse()?;
        }
        (false, true) => {
            meta.parse_nested_meta(|nested| skip_meta(&nested))?;
        }
        (false, false) => {}
    }
    Ok(())
}

/// Parses a quoted Rust identifier literal from `#[bok(<name> = "...")]`.
#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) fn parse_ident_lit(meta: &ParseNestedMeta<'_>, name: &str) -> Result<Ident> {
    let lit: LitStr = meta.value()?.parse()?;
    parse_str(&lit.value()).map_err(|err| {
        Error::new(
            lit.span(),
            format!("`{name}` must be a valid Rust identifier: {err}"),
        )
    })
}

#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
pub(super) fn validate_stem(text: &str, span: Span) -> Result<()> {
    if text.is_empty() {
        return Err(Error::new(span, "`rename` must not be empty"));
    }
    if !is_ident_fragment(text) {
        return Err(Error::new(
            span,
            "`rename` must be a valid Rust identifier stem",
        ));
    }
    Ok(())
}

#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
pub(super) fn validate_prefix(text: &str, span: Span) -> Result<()> {
    if !text.is_empty() && !is_ident_fragment(text) {
        return Err(Error::new(
            span,
            "`prefix` must be empty or a valid Rust identifier prefix",
        ));
    }
    Ok(())
}

#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
fn is_ident_fragment(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let valid_start = first == '_' || first.is_ascii_alphabetic();
    let valid_rest = chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric());
    valid_start && valid_rest
}

pub(crate) fn set_once(slot: &mut Option<Span>, span: Span, group: &str) -> Result<()> {
    if slot.is_some() {
        return Err(Error::new(
            span,
            format!("duplicate or conflicting `#[bok({group})]` option"),
        ));
    }
    *slot = Some(span);
    Ok(())
}

#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) fn set_pair_once<T>(
    slot: &mut Option<(T, Span)>,
    next: (T, Span),
    group: &str,
) -> Result<()> {
    if slot.is_some() {
        return Err(Error::new(
            next.1,
            format!("duplicate or conflicting `#[bok({group})]` option"),
        ));
    }
    *slot = Some(next);
    Ok(())
}

pub(crate) fn unknown_option<S: AsRef<str>>(
    meta: &ParseNestedMeta<'_>,
    target: &str,
    allowed: &[S],
) -> Error {
    let name = meta
        .path
        .get_ident()
        .map_or_else(|| "option".to_owned(), Ident::to_string);
    let hint = suggest::suffix(&name, allowed);
    Error::new(
        meta.path.span(),
        format!("unknown `#[bok({name})]` option on {target}{hint}"),
    )
}
