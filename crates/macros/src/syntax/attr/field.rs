//! Field options for `#[bok(...)]`.

use proc_macro2::Span;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::{Attribute, Error, Expr, ExprClosure, LitStr, Result, Token, Visibility};

#[cfg(any(feature = "with", feature = "builder"))]
use super::{BoolPolicy, IntoPolicy};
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
    /// Turn typed args into the field value with a closure.
    CustomWith(ExprClosure),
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
    pub(crate) mode: Option<(FieldMode, Span)>,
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
    mode: Option<Span>,
    getter_return: Option<Span>,
    mut_policy: Option<Span>,
    overwritable: Option<Span>,
    default: Option<Span>,
    builder_field: Option<Span>,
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
            "with" if meta.input.peek(Token![=]) => {
                let closure: ExprClosure = meta.value()?.parse()?;
                set_mode_span(&mut spans.mode, span)?;
                #[cfg(any(feature = "with", feature = "builder"))]
                {
                    self.mode = Some((FieldMode::CustomWith(closure), span));
                }
                #[cfg(not(any(feature = "with", feature = "builder")))]
                let _ = closure;
                Ok(())
            }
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
            "into" | "exact" | "flag" | "bool_param" | "nested" | "iter" | "iter_into" => {
                self.apply_setter_option(key.as_str(), span, spans, target)
            }
            "copy" | "ref" | "deref" | "mut" | "no_mut" => {
                self.apply_getter_option(key.as_str(), span, spans)
            }
            "overwritable" => {
                set_once(&mut spans.overwritable, span, "overwritable")?;
                #[cfg(feature = "builder")]
                {
                    self.overwritable = Some(span);
                }
                Ok(())
            }
            "default" => self.apply_default_option(meta, span, spans),
            "field" if matches_builder(target) => {
                self.apply_builder_field_option(meta, span, spans)
            }
            "field" => skip_meta(meta),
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

    fn apply_default_option(
        &mut self,
        meta: &ParseNestedMeta<'_>,
        span: Span,
        spans: &mut FieldSpans,
    ) -> Result<()> {
        set_once(&mut spans.default, span, "default")?;
        let fallback = parse_optional_fallback(meta)?;
        #[cfg(feature = "builder")]
        {
            self.default = Some((fallback, span));
        }
        #[cfg(not(feature = "builder"))]
        let _ = fallback;
        Ok(())
    }

    fn apply_builder_field_option(
        &mut self,
        meta: &ParseNestedMeta<'_>,
        span: Span,
        spans: &mut FieldSpans,
    ) -> Result<()> {
        set_once(&mut spans.builder_field, span, "field")?;
        let fallback = parse_optional_fallback(meta)?;
        #[cfg(feature = "builder")]
        {
            self.builder_field = Some((fallback, span));
        }
        #[cfg(not(feature = "builder"))]
        let _ = fallback;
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
            "nested" => {
                set_mode_span(&mut spans.mode, span)?;
                #[cfg(any(feature = "with", feature = "builder"))]
                {
                    self.mode = Some((FieldMode::Nested, span));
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
        self.validate_builder_field()?;
        Ok(())
    }

    #[cfg(feature = "builder")]
    fn validate_builder_field(&self) -> Result<()> {
        let Some((_, field_span)) = &self.builder_field else {
            return Ok(());
        };
        let conflict = [
            (self.skip.is_some(), "skip"),
            (self.default.is_some(), "default"),
            (self.overwritable.is_some(), "overwritable"),
            (self.into.is_some(), "into`/`exact"),
            (self.bool_policy.is_some(), "flag`/`bool_param"),
            (self.mode.is_some(), "nested`/`iter`/`with"),
            (self.rename.is_some(), "rename"),
            (self.vis.is_some(), "vis"),
        ]
        .into_iter()
        .find_map(|(present, label)| present.then_some(label));
        if let Some(label) = conflict {
            return Err(Error::new(
                *field_span,
                format!("`#[bok(field)]` cannot be combined with `{label}`"),
            ));
        }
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

fn validate_inactive_field_option(meta: &ParseNestedMeta<'_>) -> Result<()> {
    let Some(ident) = meta.path.get_ident() else {
        return Err(unknown_option(
            meta,
            "field",
            &MacroDefaults::get().options.field_opts,
        ));
    };
    let key = ident.to_string();
    if matches!(key.as_str(), "getters" | "builder" | "defaults")
        || (key == "with" && !meta.input.peek(Token![=]))
    {
        return Err(Error::new(
            meta.path.span(),
            format!("nested `#[bok({key}(...))]` scope is not allowed inside another derive scope"),
        ));
    }
    if !MacroDefaults::get().is_known_field_opt(&key) {
        return Err(unknown_option(
            meta,
            "field",
            &MacroDefaults::get().options.field_opts,
        ));
    }
    skip_meta(meta)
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
