//! Field options for `#[bok(...)]`.

use proc_macro2::Span;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::{Attribute, Error, Expr, LitStr, Result, Token, Visibility};

#[cfg(feature = "builder")]
use super::validate::validate_builder_field_conflicts;
use super::validate::validate_inactive_field_option;
#[cfg(any(feature = "with", feature = "builder"))]
use super::{
    AccumConv, AccumOp, BoolPolicy, CustomWithTarget, IntoPolicy, PushSpec, parse_push_spec,
    parse_with_target,
};
#[cfg(feature = "builder")]
use super::{BuilderGetterToggle, parse_builder_getter};
use super::{
    DeriveTarget, matches_builder, matches_getters, matches_with, normalize_stem, set_once,
    set_pair_once, skip_meta, unknown_option,
};
#[cfg(feature = "getters")]
use super::{GetterReturn, MutPolicy};
use crate::defaults::MacroDefaults;

/// How `#[bok(iter)]` or `#[bok(iter_into)]` reads items.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum IterMode {
    /// Take `impl IntoIterator<Item = Elem>`.
    Exact,
    /// Take `impl IntoIterator<Item = impl Into<Elem>>`.
    Into,
}

/// Custom setter mode on a field.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone)]
pub(crate) enum FieldMode {
    /// Update a nested field with `FnOnce(T) -> T`.
    Nested,
    /// Build a list or map from `IntoIterator`.
    Iter(IterMode),
    /// Turn typed args or a well-known path into the field value.
    CustomWith(Box<CustomWithTarget>),
}

/// Fallback used when a builder field is not set.
#[cfg(feature = "builder")]
#[derive(Clone)]
pub(crate) enum DefaultFallback {
    /// Use `Default::default()`.
    TraitDefault,
    /// Run a Rust expr when unset.
    Expr(Box<Expr>),
}

/// Parsed field options for one derive.
#[derive(Clone, Default)]
pub(crate) struct FieldOptions {
    pub(crate) skip: Option<Span>,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) into: Option<(IntoPolicy, Span)>,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) bool_policy: Option<(BoolPolicy, Span)>,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) no_bool_setter: Option<Span>,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) mode: Option<(FieldMode, Span)>,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) no_nested: Option<Span>,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) accumulators: Vec<PushSpec>,
    #[cfg(feature = "getters")]
    pub(crate) getter_return: Option<(GetterReturn, Span)>,
    #[cfg(feature = "getters")]
    pub(crate) mut_policy: Option<(MutPolicy, Span)>,
    #[cfg(feature = "builder")]
    pub(crate) overwritable: Option<Span>,
    #[cfg(feature = "builder")]
    pub(crate) default: Option<(DefaultFallback, Span)>,
    #[cfg(feature = "builder")]
    pub(crate) builder_field: Option<(DefaultFallback, Span)>,
    #[cfg(feature = "builder")]
    pub(crate) start_fn: Option<Span>,
    #[cfg(feature = "builder")]
    pub(crate) required: Option<Span>,
    #[cfg(feature = "builder")]
    pub(crate) builder_getter: Option<(BuilderGetterToggle, Span)>,
    pub(crate) rename: Option<(String, Span)>,
    pub(crate) vis: Option<(Visibility, Span)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AttrScope {
    TopLevel,
    Scoped,
}

#[derive(Default)]
struct FieldSpans {
    into: Option<Span>,
    bool_policy: Option<Span>,
    no_bool_setter: Option<Span>,
    mode: Option<Span>,
    no_nested: Option<Span>,
    getter_return: Option<Span>,
    mut_policy: Option<Span>,
    overwritable: Option<Span>,
    default: Option<Span>,
    builder_field: Option<Span>,
    start_fn: Option<Span>,
    required: Option<Span>,
    builder_getter: Option<Span>,
}

impl FieldOptions {
    pub(crate) fn parse(attrs: &[Attribute], target: DeriveTarget) -> Result<Self> {
        let mut options = Self::default();
        let mut spans = FieldSpans::default();

        for attr in attrs.iter().filter(|attr| attr.path().is_ident("bok")) {
            attr.parse_nested_meta(|meta| {
                options.apply_meta(&meta, &mut spans, target, AttrScope::TopLevel)
            })?;
        }
        options.validate()?;
        Ok(options)
    }

    fn apply_meta(
        &mut self,
        meta: &ParseNestedMeta<'_>,
        spans: &mut FieldSpans,
        target: DeriveTarget,
        scope: AttrScope,
    ) -> Result<()> {
        let span = meta.path.span();
        let Some(ident) = meta.path.get_ident() else {
            return Err(unknown_option(
                meta,
                "field",
                &MacroDefaults::get().options.field_opts,
            ));
        };
        let key = ident.to_string();
        match key.as_str() {
            "skip" => set_once(&mut self.skip, span, "skip"),
            "with" if meta.input.peek(Token![=]) => self.apply_custom_with(meta, span, spans),
            "with" | "getters" | "builder" | "defaults" => {
                if scope == AttrScope::Scoped {
                    return Err(Error::new(
                        span,
                        format!(
                            "nested `#[bok({key}(...))]` scope is not allowed inside another derive scope"
                        ),
                    ));
                }
                self.apply_scope(key.as_str(), meta, spans, target)
            }
            "into" | "exact" | "flag" | "bool_param" | "no_bool_setter" | "nested"
            | "no_nested" | "iter" | "iter_into" => {
                self.apply_setter_option(key.as_str(), span, spans, target)
            }
            "push" | "push_into" | "insert" | "insert_into" => {
                self.apply_accum_option(key.as_str(), meta)
            }
            "copy" | "ref" | "deref" | "mut" | "no_mut" => {
                self.apply_getter_option(key.as_str(), span, spans)
            }
            "overwritable" | "default" | "field" | "start_fn" | "required" | "getter"
            | "no_getter" => self.apply_builder_field_opts(key.as_str(), meta, span, spans, target),
            "rename" => {
                let lit: LitStr = meta.value()?.parse()?;
                let stem = normalize_stem(&lit.value(), lit.span())?;
                set_pair_once(&mut self.rename, (stem, span), "rename")
            }
            "vis" => {
                let vis: Visibility = meta.value()?.parse()?;
                set_pair_once(&mut self.vis, (vis, span), "vis")
            }
            _ if MacroDefaults::get().is_known_field_opt(key.as_str()) => skip_meta(meta),
            _ => Err(unknown_option(
                meta,
                "field",
                &MacroDefaults::get().options.field_opts,
            )),
        }
    }

    fn apply_custom_with(
        &mut self,
        meta: &ParseNestedMeta<'_>,
        span: Span,
        spans: &mut FieldSpans,
    ) -> Result<()> {
        set_mode_span(&mut spans.mode, span)?;
        #[cfg(any(feature = "with", feature = "builder"))]
        {
            let target = parse_with_target(meta)?;
            self.mode = Some((FieldMode::CustomWith(Box::new(target)), span));
            Ok(())
        }
        #[cfg(not(any(feature = "with", feature = "builder")))]
        skip_meta(meta)
    }

    fn apply_accum_option(&mut self, key: &str, meta: &ParseNestedMeta<'_>) -> Result<()> {
        #[cfg(any(feature = "with", feature = "builder"))]
        {
            let (op, conv) = match key {
                "push" => (AccumOp::Push, AccumConv::Exact),
                "push_into" => (AccumOp::Push, AccumConv::Into),
                "insert" => (AccumOp::Insert, AccumConv::Exact),
                _ => (AccumOp::Insert, AccumConv::Into),
            };
            self.accumulators.push(parse_push_spec(meta, op, conv)?);
            Ok(())
        }
        #[cfg(not(any(feature = "with", feature = "builder")))]
        {
            let _ = key;
            skip_meta(meta)
        }
    }

    fn apply_builder_field_opts(
        &mut self,
        key: &str,
        meta: &ParseNestedMeta<'_>,
        span: Span,
        spans: &mut FieldSpans,
        target: DeriveTarget,
    ) -> Result<()> {
        match key {
            "overwritable" => {
                set_once(&mut spans.overwritable, span, "overwritable")?;
                #[cfg(feature = "builder")]
                {
                    self.overwritable = Some(span);
                }
            }
            "default" => {
                set_once(&mut spans.default, span, "default")?;
                let fallback = parse_optional_fallback(meta)?;
                #[cfg(feature = "builder")]
                {
                    self.default = Some((fallback, span));
                }
                #[cfg(not(feature = "builder"))]
                let _ = fallback;
            }
            "field" if matches_builder(target) => {
                set_once(&mut spans.builder_field, span, "field")?;
                let fallback = parse_optional_fallback(meta)?;
                #[cfg(feature = "builder")]
                {
                    self.builder_field = Some((fallback, span));
                }
                #[cfg(not(feature = "builder"))]
                let _ = fallback;
            }
            "field" => skip_meta(meta)?,
            "start_fn" => {
                set_once(&mut spans.start_fn, span, "start_fn")?;
                #[cfg(feature = "builder")]
                {
                    self.start_fn = Some(span);
                }
            }
            "required" => {
                set_once(&mut spans.required, span, "required")?;
                #[cfg(feature = "builder")]
                {
                    self.required = Some(span);
                }
            }
            "getter" => {
                set_once(&mut spans.builder_getter, span, "getter/no_getter")?;
                #[cfg(feature = "builder")]
                {
                    let cfg = parse_builder_getter(meta)?;
                    self.builder_getter = Some((BuilderGetterToggle::Enabled(cfg), span));
                }
                #[cfg(not(feature = "builder"))]
                skip_meta(meta)?;
            }
            "no_getter" => {
                set_once(&mut spans.builder_getter, span, "getter/no_getter")?;
                #[cfg(feature = "builder")]
                {
                    self.builder_getter = Some((BuilderGetterToggle::Disabled, span));
                }
            }
            _ => {}
        }
        Ok(())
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
            "builder" => matches_builder(target),
            _ => false,
        };
        meta.parse_nested_meta(|nested| {
            if active {
                self.apply_meta(&nested, spans, target, AttrScope::Scoped)
            } else {
                validate_inactive_field_option(&nested)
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
                #[cfg(any(feature = "with", feature = "builder"))]
                {
                    self.into = Some((IntoPolicy::Into, span));
                }
            }
            "exact" => {
                set_once(&mut spans.into, span, "into/exact")?;
                #[cfg(any(feature = "with", feature = "builder"))]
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
                #[cfg(any(feature = "with", feature = "builder"))]
                {
                    self.bool_policy = Some((BoolPolicy::Flag, span));
                }
            }
            "bool_param" => {
                set_once(&mut spans.bool_policy, span, "flag/bool_param")?;
                #[cfg(any(feature = "with", feature = "builder"))]
                {
                    self.bool_policy = Some((BoolPolicy::Param, span));
                }
            }
            "no_bool_setter" => {
                set_once(&mut spans.no_bool_setter, span, "no_bool_setter")?;
                #[cfg(any(feature = "with", feature = "builder"))]
                {
                    self.no_bool_setter = Some(span);
                }
            }
            "nested" => {
                set_mode_span(&mut spans.mode, span)?;
                #[cfg(any(feature = "with", feature = "builder"))]
                {
                    self.mode = Some((FieldMode::Nested, span));
                }
            }
            "no_nested" => {
                set_once(&mut spans.no_nested, span, "no_nested")?;
                #[cfg(any(feature = "with", feature = "builder"))]
                {
                    self.no_nested = Some(span);
                }
            }
            "iter" => {
                set_mode_span(&mut spans.mode, span)?;
                #[cfg(any(feature = "with", feature = "builder"))]
                {
                    self.mode = Some((FieldMode::Iter(IterMode::Exact), span));
                }
            }
            "iter_into" => {
                set_mode_span(&mut spans.mode, span)?;
                #[cfg(any(feature = "with", feature = "builder"))]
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
            "copy" | "ref" | "deref" => {
                set_once(&mut spans.getter_return, span, "copy/ref/deref/exact")?;
                #[cfg(feature = "getters")]
                {
                    self.getter_return = Some((
                        match key {
                            "copy" => GetterReturn::Copy,
                            "ref" => GetterReturn::Ref,
                            _ => GetterReturn::Deref,
                        },
                        span,
                    ));
                }
            }
            "mut" | "no_mut" => {
                set_once(&mut spans.mut_policy, span, "mut/no_mut")?;
                #[cfg(feature = "getters")]
                {
                    self.mut_policy = Some((
                        if key == "mut" { MutPolicy::WithMut } else { MutPolicy::ReadOnly },
                        span,
                    ));
                }
            }
            _ => {}
        }
        Ok(())
    }

    #[cfg(any(feature = "with", feature = "builder"))]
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
        #[cfg(feature = "builder")]
        validate_builder_field_conflicts(self)?;
        Ok(())
    }

    #[cfg(not(any(feature = "with", feature = "builder")))]
    #[expect(
        clippy::unnecessary_wraps,
        reason = "shares uniform fallible signature with the setter validator"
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

#[cfg(feature = "builder")]
fn parse_optional_fallback(meta: &ParseNestedMeta<'_>) -> Result<DefaultFallback> {
    if meta.input.peek(Token![=]) {
        let expr: Expr = meta.value()?.parse()?;
        Ok(DefaultFallback::Expr(Box::new(expr)))
    } else {
        Ok(DefaultFallback::TraitDefault)
    }
}

#[cfg(not(feature = "builder"))]
fn parse_optional_fallback(meta: &ParseNestedMeta<'_>) -> Result<()> {
    if meta.input.peek(Token![=]) {
        let _expr: Expr = meta.value()?.parse()?;
    }
    Ok(())
}
