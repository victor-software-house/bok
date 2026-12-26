//! Field-level `#[bok(...)]` parsing shared across derives.

use proc_macro2::Span;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::{Attribute, Error, ExprClosure, LitStr, Result, Token, Visibility};

#[cfg(feature = "with")]
use super::{BoolPolicy, IntoPolicy};
use super::{
    DeriveTarget, matches_getters, matches_with, set_once, set_pair_once, skip_meta,
    unknown_option, validate_stem,
};
#[cfg(feature = "getters")]
use super::{GetterReturn, MutPolicy};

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
    "copy",
    "ref",
    "deref",
    "mut",
    "no_mut",
    "getters",
    "builder",
    "defaults",
    "key",
    "default",
];

/// Controls collection conversion for `#[bok(iter)]` and `#[bok(iter_into)]`.
#[cfg(feature = "with")]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum IterMode {
    /// Accept `impl IntoIterator<Item = Elem>`.
    Exact,
    /// Accept `impl IntoIterator<Item = impl Into<Elem>>` (or pair of `Into`).
    Into,
}

/// Mutually exclusive setter override modes on a single field.
#[cfg(feature = "with")]
#[derive(Clone)]
pub(crate) enum FieldMode {
    /// Transform a nested struct (or `Option<Nested>`) via `FnOnce(T) -> T`.
    Nested,
    /// Replace a collection from `IntoIterator`.
    Iter(IterMode),
    /// Transform explicit parameters into the field value via a user closure.
    CustomWith(ExprClosure),
}

/// Field-level `#[bok(...)]` configuration for a specific derive target.
#[derive(Clone, Default)]
pub(crate) struct FieldOptions {
    pub(crate) skip: Option<Span>,
    #[cfg(feature = "with")]
    pub(crate) into: Option<(IntoPolicy, Span)>,
    #[cfg(feature = "with")]
    pub(crate) bool_policy: Option<(BoolPolicy, Span)>,
    #[cfg(feature = "with")]
    pub(crate) mode: Option<(FieldMode, Span)>,
    #[cfg(feature = "getters")]
    pub(crate) getter_return: Option<(GetterReturn, Span)>,
    #[cfg(feature = "getters")]
    pub(crate) mut_policy: Option<(MutPolicy, Span)>,
    pub(crate) rename: Option<(String, Span)>,
    pub(crate) vis: Option<(Visibility, Span)>,
}

#[derive(Default)]
struct FieldSpans {
    into: Option<Span>,
    bool_policy: Option<Span>,
    mode: Option<Span>,
    getter_return: Option<Span>,
    mut_policy: Option<Span>,
}

impl FieldOptions {
    pub(crate) fn parse(attrs: &[Attribute], target: DeriveTarget) -> Result<Self> {
        let mut options = Self::default();
        let mut spans = FieldSpans::default();

        for attr in attrs.iter().filter(|attr| attr.path().is_ident("bok")) {
            attr.parse_nested_meta(|meta| options.apply_meta(&meta, &mut spans, target))?;
        }
        options.validate()?;
        Ok(options)
    }

    fn apply_meta(
        &mut self,
        meta: &ParseNestedMeta<'_>,
        spans: &mut FieldSpans,
        target: DeriveTarget,
    ) -> Result<()> {
        let span = meta.path.span();
        let Some(ident) = meta.path.get_ident() else {
            return Err(unknown_option(meta, "field", FIELD_OPTIONS));
        };
        let key = ident.to_string();
        match key.as_str() {
            "skip" => set_once(&mut self.skip, span, "skip"),
            "with" if meta.input.peek(Token![=]) => {
                let closure: ExprClosure = meta.value()?.parse()?;
                set_mode_span(&mut spans.mode, span)?;
                #[cfg(feature = "with")]
                {
                    self.mode = Some((FieldMode::CustomWith(closure), span));
                }
                #[cfg(not(feature = "with"))]
                let _ = closure;
                Ok(())
            }
            "with" | "getters" | "builder" | "defaults" => {
                self.apply_scope(key.as_str(), meta, spans, target)
            }
            "into" | "exact" | "flag" | "bool_param" | "nested" | "iter" | "iter_into" => {
                self.apply_setter_option(key.as_str(), span, spans, target)
            }
            "copy" | "ref" | "deref" | "mut" | "no_mut" => {
                self.apply_getter_option(key.as_str(), span, spans)
            }
            "rename" => {
                let lit: LitStr = meta.value()?.parse()?;
                let text = lit.value();
                validate_stem(&text, lit.span())?;
                set_pair_once(&mut self.rename, (text, span), "rename")
            }
            "vis" => {
                let vis: Visibility = meta.value()?.parse()?;
                set_pair_once(&mut self.vis, (vis, span), "vis")
            }
            "key" | "default" => skip_meta(meta),
            _ => Err(unknown_option(meta, "field", FIELD_OPTIONS)),
        }
    }

    fn apply_scope(
        &mut self,
        scope: &str,
        meta: &ParseNestedMeta<'_>,
        spans: &mut FieldSpans,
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

    fn apply_setter_option(
        &mut self,
        key: &str,
        span: Span,
        spans: &mut FieldSpans,
        target: DeriveTarget,
    ) -> Result<()> {
        match key {
            "into" => {
                set_once(&mut spans.into, span, "into/exact")?;
                #[cfg(feature = "with")]
                {
                    self.into = Some((IntoPolicy::Into, span));
                }
            }
            "exact" => {
                set_once(&mut spans.into, span, "into/exact")?;
                #[cfg(feature = "with")]
                {
                    self.into = Some((IntoPolicy::Exact, span));
                }
                #[cfg(feature = "getters")]
                if matches_getters(target) {
                    set_once(&mut spans.getter_return, span, "copy/ref/deref/exact")?;
                    self.getter_return = Some((GetterReturn::Ref, span));
                }
                #[cfg(not(feature = "getters"))]
                let _ = target;
            }
            "flag" => {
                set_once(&mut spans.bool_policy, span, "flag/bool_param")?;
                #[cfg(feature = "with")]
                {
                    self.bool_policy = Some((BoolPolicy::Flag, span));
                }
            }
            "bool_param" => {
                set_once(&mut spans.bool_policy, span, "flag/bool_param")?;
                #[cfg(feature = "with")]
                {
                    self.bool_policy = Some((BoolPolicy::Param, span));
                }
            }
            "nested" => {
                set_mode_span(&mut spans.mode, span)?;
                #[cfg(feature = "with")]
                {
                    self.mode = Some((FieldMode::Nested, span));
                }
            }
            "iter" => {
                set_mode_span(&mut spans.mode, span)?;
                #[cfg(feature = "with")]
                {
                    self.mode = Some((FieldMode::Iter(IterMode::Exact), span));
                }
            }
            "iter_into" => {
                set_mode_span(&mut spans.mode, span)?;
                #[cfg(feature = "with")]
                {
                    self.mode = Some((FieldMode::Iter(IterMode::Into), span));
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn apply_getter_option(&mut self, key: &str, span: Span, spans: &mut FieldSpans) -> Result<()> {
        match key {
            "copy" => {
                set_once(&mut spans.getter_return, span, "copy/ref/deref/exact")?;
                #[cfg(feature = "getters")]
                {
                    self.getter_return = Some((GetterReturn::Copy, span));
                }
            }
            "ref" => {
                set_once(&mut spans.getter_return, span, "copy/ref/deref/exact")?;
                #[cfg(feature = "getters")]
                {
                    self.getter_return = Some((GetterReturn::Ref, span));
                }
            }
            "deref" => {
                set_once(&mut spans.getter_return, span, "copy/ref/deref/exact")?;
                #[cfg(feature = "getters")]
                {
                    self.getter_return = Some((GetterReturn::Deref, span));
                }
            }
            "mut" => {
                set_once(&mut spans.mut_policy, span, "mut/no_mut")?;
                #[cfg(feature = "getters")]
                {
                    self.mut_policy = Some((MutPolicy::WithMut, span));
                }
            }
            "no_mut" => {
                set_once(&mut spans.mut_policy, span, "mut/no_mut")?;
                #[cfg(feature = "getters")]
                {
                    self.mut_policy = Some((MutPolicy::ReadOnly, span));
                }
            }
            _ => {}
        }
        Ok(())
    }

    #[cfg(feature = "with")]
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

    #[cfg(not(feature = "with"))]
    #[expect(
        clippy::unnecessary_wraps,
        reason = "shares uniform fallible signature with the `with`-enabled validator"
    )]
    fn validate(&self) -> Result<()> {
        Ok(())
    }
}

fn set_mode_span(slot: &mut Option<Span>, span: Span) -> Result<()> {
    if slot.is_some() {
        return Err(Error::new(
            span,
            "cannot combine `nested`, `iter`/`iter_into`, and `with = ...` on the same field",
        ));
    }
    *slot = Some(span);
    Ok(())
}
