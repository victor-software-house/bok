//! Shared `#[bok(...)]` struct and field attribute parsing across derives.

mod field;

use proc_macro2::Span;
use quote::format_ident;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::token::Paren;
use syn::{Attribute, Error, Expr, Ident, Lit, LitStr, Meta, Result, Token, Visibility, parse_str};

pub(crate) use self::field::FieldOptions;
#[cfg(feature = "with")]
pub(crate) use self::field::{FieldMode, IterMode};
use crate::defaults::MacroDefaults;
use crate::suggest;

const STRUCT_OPTIONS: &[&str] = &[
    "into",
    "exact",
    "flag",
    "bool_param",
    "prefix",
    "no_prefix",
    "vis",
    "copy",
    "ref",
    "deref",
    "mut",
    "no_mut",
    "with",
    "getters",
    "builder",
    "defaults",
    "file",
    "format",
    "section",
    "const_defaults",
    "const_name",
    "fn_name",
    "no_default_impl",
    "allow_unknown",
];

/// Identifies which derive macro is reading shared `#[bok(...)]` options.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeriveTarget {
    #[cfg(feature = "with")]
    With,
    #[cfg(feature = "getters")]
    Getters,
}

/// Controls whether fields default to `impl Into<T>` or take exact types.
#[cfg(feature = "with")]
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
#[cfg(feature = "with")]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum BoolPolicy {
    /// Emit zero-arg `with_<flag>()` and `without_<flag>()` toggles.
    #[default]
    Flag,
    /// Emit a single `with_<flag>(bool)` setter.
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
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) enum PrefixPolicy {
    /// Use the derive's built-in default prefix (`"with_"` for `With`, `""` for
    /// `Getters`).
    #[default]
    Default,
    /// Use an explicit custom prefix such as `set_` or `get_`.
    Custom(String),
    /// Emit bare method names with no prefix.
    None,
}

impl PrefixPolicy {
    pub(crate) fn resolve<'a>(&'a self, default_prefix: &'a str) -> &'a str {
        match self {
            Self::Default => default_prefix,
            Self::Custom(prefix) => prefix.as_str(),
            Self::None => "",
        }
    }
}

/// Struct-level `#[bok(...)]` configuration for a specific derive target.
#[derive(Clone, Default)]
pub(crate) struct StructOptions {
    #[cfg(feature = "with")]
    pub(crate) into: IntoPolicy,
    #[cfg(feature = "with")]
    pub(crate) bool_policy: BoolPolicy,
    #[cfg(feature = "getters")]
    pub(crate) getter_return: GetterReturn,
    #[cfg(feature = "getters")]
    pub(crate) mut_policy: MutPolicy,
    pub(crate) prefix: PrefixPolicy,
    pub(crate) vis: Option<Visibility>,
}

#[derive(Default)]
struct StructSpans {
    into: Option<Span>,
    bool_policy: Option<Span>,
    getter_return: Option<Span>,
    mut_policy: Option<Span>,
    prefix: Option<Span>,
    vis: Option<Span>,
}

impl StructOptions {
    pub(crate) fn parse(attrs: &[Attribute], target: DeriveTarget) -> Result<Self> {
        let mut options = Self::default();
        let mut spans = StructSpans::default();

        for attr in attrs.iter().filter(|attr| attr.path().is_ident("bok")) {
            attr.parse_nested_meta(|meta| options.apply_meta(&meta, &mut spans, target))?;
        }
        Ok(options)
    }

    fn apply_meta(
        &mut self,
        meta: &ParseNestedMeta<'_>,
        spans: &mut StructSpans,
        target: DeriveTarget,
    ) -> Result<()> {
        let span = meta.path.span();
        let Some(ident) = meta.path.get_ident() else {
            return Err(unknown_option(meta, "struct", STRUCT_OPTIONS));
        };
        let key = ident.to_string();
        match key.as_str() {
            "with" | "getters" | "builder" | "defaults" => {
                self.apply_scope(key.as_str(), meta, spans, target)
            }
            "into" | "exact" | "flag" | "bool_param" => {
                self.apply_setter_policy(key.as_str(), span, spans, target)
            }
            "copy" | "ref" | "deref" | "mut" | "no_mut" => {
                self.apply_getter_policy(key.as_str(), span, spans)
            }
            "prefix" => {
                set_once(&mut spans.prefix, span, "prefix/no_prefix")?;
                let lit: LitStr = meta.value()?.parse()?;
                let text = lit.value();
                validate_prefix(&text, lit.span())?;
                self.prefix =
                    if text.is_empty() { PrefixPolicy::None } else { PrefixPolicy::Custom(text) };
                Ok(())
            }
            "no_prefix" => {
                set_once(&mut spans.prefix, span, "prefix/no_prefix")?;
                self.prefix = PrefixPolicy::None;
                Ok(())
            }
            "vis" => {
                set_once(&mut spans.vis, span, "vis")?;
                self.vis = Some(meta.value()?.parse()?);
                Ok(())
            }
            "file" | "format" | "section" | "const_defaults" | "const_name" | "fn_name"
            | "no_default_impl" | "allow_unknown" => skip_meta(meta),
            _ => Err(unknown_option(meta, "struct", STRUCT_OPTIONS)),
        }
    }

    fn apply_scope(
        &mut self,
        scope: &str,
        meta: &ParseNestedMeta<'_>,
        spans: &mut StructSpans,
        target: DeriveTarget,
    ) -> Result<()> {
        let active = match scope {
            "with" => matches_with(target),
            "getters" => matches_getters(target),
            _ => false,
        };
        meta.parse_nested_meta(|nested| {
            if active {
                self.apply_meta(&nested, spans, target)
            } else {
                skip_meta(&nested)
            }
        })
    }

    fn apply_setter_policy(
        &mut self,
        key: &str,
        span: Span,
        spans: &mut StructSpans,
        target: DeriveTarget,
    ) -> Result<()> {
        match key {
            "into" => {
                set_once(&mut spans.into, span, "into/exact")?;
                #[cfg(feature = "with")]
                {
                    self.into = IntoPolicy::Into;
                }
            }
            "exact" => {
                set_once(&mut spans.into, span, "into/exact")?;
                #[cfg(feature = "with")]
                {
                    self.into = IntoPolicy::Exact;
                }
                #[cfg(feature = "getters")]
                if matches_getters(target) {
                    set_once(&mut spans.getter_return, span, "copy/ref/deref/exact")?;
                    self.getter_return = GetterReturn::Ref;
                }
                #[cfg(not(feature = "getters"))]
                let _ = target;
            }
            "flag" => {
                set_once(&mut spans.bool_policy, span, "flag/bool_param")?;
                #[cfg(feature = "with")]
                {
                    self.bool_policy = BoolPolicy::Flag;
                }
            }
            "bool_param" => {
                set_once(&mut spans.bool_policy, span, "flag/bool_param")?;
                #[cfg(feature = "with")]
                {
                    self.bool_policy = BoolPolicy::Param;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn apply_getter_policy(
        &mut self,
        key: &str,
        span: Span,
        spans: &mut StructSpans,
    ) -> Result<()> {
        match key {
            "copy" => {
                set_once(&mut spans.getter_return, span, "copy/ref/deref/exact")?;
                #[cfg(feature = "getters")]
                {
                    self.getter_return = GetterReturn::Copy;
                }
            }
            "ref" => {
                set_once(&mut spans.getter_return, span, "copy/ref/deref/exact")?;
                #[cfg(feature = "getters")]
                {
                    self.getter_return = GetterReturn::Ref;
                }
            }
            "deref" => {
                set_once(&mut spans.getter_return, span, "copy/ref/deref/exact")?;
                #[cfg(feature = "getters")]
                {
                    self.getter_return = GetterReturn::Deref;
                }
            }
            "mut" => {
                set_once(&mut spans.mut_policy, span, "mut/no_mut")?;
                #[cfg(feature = "getters")]
                {
                    self.mut_policy = MutPolicy::WithMut;
                }
            }
            "no_mut" => {
                set_once(&mut spans.mut_policy, span, "mut/no_mut")?;
                #[cfg(feature = "getters")]
                {
                    self.mut_policy = MutPolicy::ReadOnly;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// Extracts the first non-empty rustdoc line from a field's `#[doc = "..."]`
/// attributes for synthesized method docs.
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
pub(crate) fn raw_stem(ident: &Ident) -> String {
    let text = ident.to_string();
    text.strip_prefix("r#").unwrap_or(&text).to_owned()
}

/// Builds a safe method ident from `prefix` and `stem`, rejecting reserved
/// non-raw identifiers when `prefix` is empty.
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

pub(super) fn skip_meta(meta: &ParseNestedMeta<'_>) -> Result<()> {
    if meta.input.peek(Token![=]) {
        let _: Expr = meta.value()?.parse()?;
    } else if meta.input.peek(Paren) {
        meta.parse_nested_meta(|nested| skip_meta(&nested))?;
    }
    Ok(())
}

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

fn validate_prefix(text: &str, span: Span) -> Result<()> {
    if !text.is_empty() && !is_ident_fragment(text) {
        return Err(Error::new(
            span,
            "`prefix` must be empty or a valid Rust identifier prefix",
        ));
    }
    Ok(())
}

fn is_ident_fragment(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let valid_start = first == '_' || first.is_ascii_alphabetic();
    let valid_rest = chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric());
    valid_start && valid_rest
}

pub(super) fn set_once(slot: &mut Option<Span>, span: Span, group: &str) -> Result<()> {
    if slot.is_some() {
        return Err(Error::new(
            span,
            format!("duplicate or conflicting `#[bok({group})]` option"),
        ));
    }
    *slot = Some(span);
    Ok(())
}

pub(super) fn set_pair_once<T>(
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

pub(super) fn unknown_option(meta: &ParseNestedMeta<'_>, target: &str, allowed: &[&str]) -> Error {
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
