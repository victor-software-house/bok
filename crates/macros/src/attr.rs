//! Shared `#[bok(...)]` struct and field attribute parsing.

use proc_macro2::Span;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::token::Paren;
use syn::{
    Attribute, Error, Expr, ExprClosure, Ident, Lit, LitStr, Meta, Result, Token, Visibility,
};

use crate::suggest;

const STRUCT_OPTIONS: &[&str] = &[
    "into",
    "exact",
    "flag",
    "bool_param",
    "prefix",
    "no_prefix",
    "vis",
    "with",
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

const FIELD_OPTIONS: &[&str] = &[
    "skip",
    "into",
    "exact",
    "flag",
    "bool_param",
    "nested",
    "iter",
    "iter_into",
    "with",
    "rename",
    "vis",
    "defaults",
    "key",
    "default",
];

/// Controls whether fields default to `impl Into<T>` or take exact types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BoolPolicy {
    /// Emit zero-arg `with_<flag>()` and `without_<flag>()` toggles.
    #[default]
    Flag,
    /// Emit a single `with_<flag>(bool)` setter.
    Param,
}

/// Controls the method name prefix for `#[derive(With)]`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum PrefixPolicy {
    /// Use the default `with_` prefix.
    #[default]
    Default,
    /// Use an explicit custom prefix such as `set_`.
    Custom(String),
    /// Emit bare method names with no prefix.
    None,
}

impl PrefixPolicy {
    pub(crate) fn as_str(&self) -> &str {
        match self {
            Self::Default => "with_",
            Self::Custom(prefix) => prefix.as_str(),
            Self::None => "",
        }
    }
}

/// Controls collection conversion for `#[bok(iter)]` and `#[bok(iter_into)]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IterMode {
    /// Accept `impl IntoIterator<Item = Elem>`.
    Exact,
    /// Accept `impl IntoIterator<Item = impl Into<Elem>>` (or pair of `Into`).
    Into,
}

/// Mutually exclusive setter override modes on a single field.
#[derive(Clone)]
pub(crate) enum FieldMode {
    /// Transform a nested struct (or `Option<Nested>`) via `FnOnce(T) -> T`.
    Nested,
    /// Replace a collection from `IntoIterator`.
    Iter(IterMode),
    /// Transform explicit parameters into the field value via a user closure.
    CustomWith(ExprClosure),
}

/// Struct-level `#[bok(...)]` configuration.
#[derive(Clone, Default)]
pub(crate) struct StructOptions {
    pub(crate) into: IntoPolicy,
    pub(crate) bool_policy: BoolPolicy,
    pub(crate) prefix: PrefixPolicy,
    pub(crate) vis: Option<Visibility>,
}

/// Field-level `#[bok(...)]` configuration.
#[derive(Clone, Default)]
pub(crate) struct FieldOptions {
    pub(crate) skip: Option<Span>,
    pub(crate) into: Option<(IntoPolicy, Span)>,
    pub(crate) bool_policy: Option<(BoolPolicy, Span)>,
    pub(crate) mode: Option<(FieldMode, Span)>,
    pub(crate) rename: Option<(String, Span)>,
    pub(crate) vis: Option<(Visibility, Span)>,
}

impl StructOptions {
    pub(crate) fn parse(attrs: &[Attribute]) -> Result<Self> {
        let mut options = Self::default();
        let mut into_span: Option<Span> = None;
        let mut bool_span: Option<Span> = None;
        let mut prefix_span: Option<Span> = None;
        let mut vis_span: Option<Span> = None;

        for attr in attrs.iter().filter(|attr| attr.path().is_ident("bok")) {
            attr.parse_nested_meta(|meta| {
                let span = meta.path.span();
                let Some(ident) = meta.path.get_ident() else {
                    return Err(unknown_option(&meta, "struct", STRUCT_OPTIONS));
                };
                match ident.to_string().as_str() {
                    "into" => {
                        set_once(&mut into_span, span, "into/exact")?;
                        options.into = IntoPolicy::Into;
                    }
                    "exact" => {
                        set_once(&mut into_span, span, "into/exact")?;
                        options.into = IntoPolicy::Exact;
                    }
                    "flag" => {
                        set_once(&mut bool_span, span, "flag/bool_param")?;
                        options.bool_policy = BoolPolicy::Flag;
                    }
                    "bool_param" => {
                        set_once(&mut bool_span, span, "flag/bool_param")?;
                        options.bool_policy = BoolPolicy::Param;
                    }
                    "prefix" => {
                        set_once(&mut prefix_span, span, "prefix/no_prefix")?;
                        let lit: LitStr = meta.value()?.parse()?;
                        let value = lit.value();
                        validate_prefix(&value, lit.span())?;
                        options.prefix = if value.is_empty() {
                            PrefixPolicy::None
                        } else {
                            PrefixPolicy::Custom(value)
                        };
                    }
                    "no_prefix" => {
                        set_once(&mut prefix_span, span, "prefix/no_prefix")?;
                        options.prefix = PrefixPolicy::None;
                    }
                    "vis" => {
                        set_once(&mut vis_span, span, "vis")?;
                        options.vis = Some(meta.value()?.parse()?);
                    }
                    "defaults" | "file" | "format" | "section" | "const_defaults"
                    | "const_name" | "fn_name" | "no_default_impl" | "allow_unknown" => {
                        skip_meta(&meta)?;
                    }
                    _ => return Err(unknown_option(&meta, "struct", STRUCT_OPTIONS)),
                }
                Ok(())
            })?;
        }
        Ok(options)
    }
}

impl FieldOptions {
    pub(crate) fn parse(attrs: &[Attribute]) -> Result<Self> {
        let mut options = Self::default();

        for attr in attrs.iter().filter(|attr| attr.path().is_ident("bok")) {
            attr.parse_nested_meta(|meta| options.apply_meta(&meta))?;
        }
        options.validate()?;
        Ok(options)
    }

    fn apply_meta(&mut self, meta: &ParseNestedMeta<'_>) -> Result<()> {
        let span = meta.path.span();
        let Some(ident) = meta.path.get_ident() else {
            return Err(unknown_option(meta, "field", FIELD_OPTIONS));
        };
        match ident.to_string().as_str() {
            "skip" => set_once(&mut self.skip, span, "skip")?,
            "into" => set_pair_once(&mut self.into, (IntoPolicy::Into, span), "into/exact")?,
            "exact" => set_pair_once(&mut self.into, (IntoPolicy::Exact, span), "into/exact")?,
            "flag" => set_pair_once(
                &mut self.bool_policy,
                (BoolPolicy::Flag, span),
                "flag/bool_param",
            )?,
            "bool_param" => set_pair_once(
                &mut self.bool_policy,
                (BoolPolicy::Param, span),
                "flag/bool_param",
            )?,
            "nested" => set_mode_once(&mut self.mode, FieldMode::Nested, span)?,
            "iter" => set_mode_once(&mut self.mode, FieldMode::Iter(IterMode::Exact), span)?,
            "iter_into" => set_mode_once(&mut self.mode, FieldMode::Iter(IterMode::Into), span)?,
            "with" => {
                let closure: ExprClosure = meta.value()?.parse()?;
                set_mode_once(&mut self.mode, FieldMode::CustomWith(closure), span)?;
            }
            "rename" => {
                let lit: LitStr = meta.value()?.parse()?;
                let value = lit.value();
                validate_stem(&value, lit.span())?;
                set_pair_once(&mut self.rename, (value, span), "rename")?;
            }
            "vis" => {
                let vis: Visibility = meta.value()?.parse()?;
                set_pair_once(&mut self.vis, (vis, span), "vis")?;
            }
            "defaults" | "key" | "default" => skip_meta(meta)?,
            _ => return Err(unknown_option(meta, "field", FIELD_OPTIONS)),
        }
        Ok(())
    }

    fn validate(&self) -> Result<()> {
        if let (Some((mode, span)), Some(_)) = (&self.mode, self.into) {
            let message = match mode {
                FieldMode::Nested => "`nested` cannot be combined with `into` or `exact`",
                FieldMode::Iter(_) => {
                    "use `iter_into` instead of combining `iter` with `into` or `exact`"
                }
                FieldMode::CustomWith(_) => {
                    "`with = ...` cannot be combined with `into` or `exact`"
                }
            };
            return Err(Error::new(*span, message));
        }
        if let (Some(_), Some((_, bool_span))) = (&self.mode, self.bool_policy) {
            return Err(Error::new(
                bool_span,
                "`flag` and `bool_param` cannot be combined with `nested`, `iter`/`iter_into`, or `with = ...`",
            ));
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

/// Strips a leading `r#` raw-identifier prefix so `r#type` formats as
/// `with_type`.
pub(crate) fn raw_stem(ident: &Ident) -> String {
    let text = ident.to_string();
    text.strip_prefix("r#").unwrap_or(&text).to_owned()
}

fn validate_stem(value: &str, span: Span) -> Result<()> {
    if value.is_empty() {
        return Err(Error::new(span, "`rename` must not be empty"));
    }
    if !is_ident_fragment(value) {
        return Err(Error::new(
            span,
            "`rename` must be a valid Rust identifier stem",
        ));
    }
    Ok(())
}

fn validate_prefix(value: &str, span: Span) -> Result<()> {
    if !value.is_empty() && !is_ident_fragment(value) {
        return Err(Error::new(
            span,
            "`prefix` must be empty or a valid Rust identifier prefix",
        ));
    }
    Ok(())
}

fn is_ident_fragment(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let valid_start = first == '_' || first.is_ascii_alphabetic();
    let valid_rest = chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric());
    valid_start && valid_rest
}

fn set_once(slot: &mut Option<Span>, span: Span, group: &str) -> Result<()> {
    if slot.is_some() {
        return Err(Error::new(
            span,
            format!("duplicate or conflicting `#[bok({group})]` option"),
        ));
    }
    *slot = Some(span);
    Ok(())
}

fn set_pair_once<T>(slot: &mut Option<(T, Span)>, next: (T, Span), group: &str) -> Result<()> {
    if slot.is_some() {
        return Err(Error::new(
            next.1,
            format!("duplicate or conflicting `#[bok({group})]` option"),
        ));
    }
    *slot = Some(next);
    Ok(())
}

fn set_mode_once(slot: &mut Option<(FieldMode, Span)>, mode: FieldMode, span: Span) -> Result<()> {
    if slot.is_some() {
        return Err(Error::new(
            span,
            "cannot combine `nested`, `iter`/`iter_into`, and `with = ...` on the same field",
        ));
    }
    *slot = Some((mode, span));
    Ok(())
}

fn skip_meta(meta: &ParseNestedMeta<'_>) -> Result<()> {
    if meta.input.peek(Token![=]) {
        let _: Expr = meta.value()?.parse()?;
    } else if meta.input.peek(Paren) {
        meta.parse_nested_meta(|nested| skip_meta(&nested))?;
    }
    Ok(())
}

fn unknown_option(meta: &ParseNestedMeta<'_>, target: &str, allowed: &[&str]) -> Error {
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
