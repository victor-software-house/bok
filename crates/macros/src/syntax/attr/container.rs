//! Struct options for `#[bok(...)]`.

use proc_macro2::Span;
#[cfg(feature = "builder")]
use syn::Ident;
use syn::meta::ParseNestedMeta;
#[cfg(any(feature = "with", feature = "builder"))]
use syn::parenthesized;
use syn::spanned::Spanned;
use syn::{Attribute, Error, LitStr, Path, Result, Visibility};

#[cfg(feature = "with")]
use super::NestedDefault;
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
use super::PrefixPolicy;
use super::validate::validate_inactive_struct_option;
#[cfg(any(feature = "with", feature = "builder"))]
use super::{BoolPolicy, BoolSetterPolicy, ConstMode, IntoPolicy};
#[cfg(feature = "builder")]
use super::{
    BuilderDerives, BuilderGetterDefault, DefaultImplMode, IntoFutureMode, OverwritePolicy,
    ToBuilderMode, parse_derive_list,
};
use super::{
    DeriveTarget, matches_builder, matches_getters, matches_with, parse_ident_lit, set_once,
    skip_meta, unknown_option, validate_prefix,
};
#[cfg(feature = "getters")]
use super::{GetterReturn, MutPolicy, validate_suffix};
use crate::defaults::MacroDefaults;
#[cfg(any(feature = "with", feature = "builder"))]
use crate::type_pattern::{OnRule, parse_on_rule};

/// Parsed struct options for one derive.
#[derive(Clone, Default)]
pub(crate) struct StructOptions {
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) into: IntoPolicy,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) bool_policy: BoolPolicy,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) bool_setter: BoolSetterPolicy,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) on_rules: Vec<OnRule>,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) const_mode: ConstMode,
    #[cfg(feature = "with")]
    pub(crate) nested_default: NestedDefault,
    #[cfg(feature = "getters")]
    pub(crate) getter_return: GetterReturn,
    #[cfg(feature = "getters")]
    pub(crate) mut_policy: MutPolicy,
    #[cfg(feature = "getters")]
    pub(crate) suffix: Option<String>,
    #[cfg(feature = "builder")]
    pub(crate) builder_name: Option<Ident>,
    #[cfg(feature = "builder")]
    pub(crate) state_mod: Option<Ident>,
    #[cfg(feature = "builder")]
    pub(crate) start_fn: Option<Ident>,
    #[cfg(feature = "builder")]
    pub(crate) finish_fn: Option<Ident>,
    #[cfg(feature = "builder")]
    pub(crate) to_builder_fn: Option<Ident>,
    #[cfg(feature = "builder")]
    pub(crate) to_builder_mode: ToBuilderMode,
    #[cfg(feature = "builder")]
    pub(crate) overwrite: OverwritePolicy,
    #[cfg(feature = "builder")]
    pub(crate) builder_getter: BuilderGetterDefault,
    #[cfg(feature = "builder")]
    pub(crate) builder_derives: BuilderDerives,
    #[cfg(feature = "builder")]
    pub(crate) default_impl: DefaultImplMode,
    #[cfg(feature = "builder")]
    pub(crate) into_future: Option<IntoFutureMode>,
    #[cfg(feature = "builder")]
    pub(crate) crate_path: Option<Path>,
    #[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
    pub(crate) prefix: PrefixPolicy,
    pub(crate) vis: Option<Visibility>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AttrScope {
    TopLevel,
    Scoped,
}

#[derive(Default)]
struct StructSpans {
    into: Option<Span>,
    bool_policy: Option<Span>,
    no_bool_setter: Option<Span>,
    const_fn: Option<Span>,
    struct_nested: Option<Span>,
    getter_return: Option<Span>,
    mut_policy: Option<Span>,
    suffix: Option<Span>,
    builder_name: Option<Span>,
    state_mod: Option<Span>,
    start_fn: Option<Span>,
    finish_fn: Option<Span>,
    to_builder: Option<Span>,
    overwritable: Option<Span>,
    builder_getter: Option<Span>,
    default_impl: Option<Span>,
    crate_path: Option<Span>,
    top_level_prefix: Option<Span>,
    scoped_prefix: Option<Span>,
    vis: Option<Span>,
}

impl StructOptions {
    pub(crate) fn parse(attrs: &[Attribute], target: DeriveTarget) -> Result<Self> {
        let mut options = Self::default();
        let mut spans = StructSpans::default();

        for attr in attrs.iter().filter(|attr| attr.path().is_ident("bok")) {
            attr.parse_nested_meta(|meta| {
                options.apply_meta(&meta, &mut spans, target, AttrScope::TopLevel)
            })?;
        }
        Ok(options)
    }

    fn apply_meta(
        &mut self,
        meta: &ParseNestedMeta<'_>,
        spans: &mut StructSpans,
        target: DeriveTarget,
        scope: AttrScope,
    ) -> Result<()> {
        let span = meta.path.span();
        let Some(ident) = meta.path.get_ident() else {
            return Err(unknown_option(
                meta,
                "struct",
                &MacroDefaults::get().options.struct_opts,
            ));
        };
        let key = ident.to_string();
        match key.as_str() {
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
            "into" | "exact" | "flag" | "bool_param" | "no_bool_setter" | "const" | "const_fn"
            | "nested" => self.apply_setter_policy(key.as_str(), span, spans, target),
            "on" => self.apply_on_option(meta, span),
            "copy" | "ref" | "deref" | "mut" | "no_mut" | "suffix" => {
                self.apply_getter_policy(key.as_str(), meta, span, spans)
            }
            "builder_name" | "state_mod" | "start_fn" | "finish_fn" | "to_builder_fn"
            | "no_to_builder" | "overwritable" | "getter" | "no_getter" | "derive"
            | "default_impl" | "crate" => {
                self.apply_builder_option(key.as_str(), meta, span, spans)
            }
            "prefix" => self.apply_prefix(meta, span, spans, target, scope),
            "no_prefix" => {
                set_once(prefix_slot(spans, scope, target), span, "prefix/no_prefix")?;
                if matches_builder(target) && scope == AttrScope::TopLevel {
                    return Ok(());
                }
                self.prefix = PrefixPolicy::None;
                Ok(())
            }
            "vis" => {
                set_once(&mut spans.vis, span, "vis")?;
                self.vis = Some(meta.value()?.parse()?);
                Ok(())
            }
            _ if MacroDefaults::get().is_known_struct_opt(key.as_str()) => skip_meta(meta),
            _ => Err(unknown_option(
                meta,
                "struct",
                &MacroDefaults::get().options.struct_opts,
            )),
        }
    }

    fn apply_prefix(
        &mut self,
        meta: &ParseNestedMeta<'_>,
        span: Span,
        spans: &mut StructSpans,
        target: DeriveTarget,
        scope: AttrScope,
    ) -> Result<()> {
        let lit: LitStr = meta.value()?.parse()?;
        let text = lit.value();
        validate_prefix(&text, lit.span())?;
        set_once(prefix_slot(spans, scope, target), span, "prefix/no_prefix")?;
        if matches_builder(target) && scope == AttrScope::TopLevel {
            return Ok(());
        }
        self.prefix = if text.is_empty() { PrefixPolicy::None } else { PrefixPolicy::Custom(text) };
        Ok(())
    }

    fn apply_on_option(&mut self, meta: &ParseNestedMeta<'_>, span: Span) -> Result<()> {
        #[cfg(any(feature = "with", feature = "builder"))]
        {
            let content;
            parenthesized!(content in meta.input);
            let rule = parse_on_rule(&content)?;
            self.on_rules.push(rule);
            let _ = span;
            Ok(())
        }
        #[cfg(not(any(feature = "with", feature = "builder")))]
        {
            let _ = span;
            skip_meta(meta)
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
            "builder" => matches_builder(target),
            _ => false,
        };
        meta.parse_nested_meta(|nested| {
            if active {
                self.apply_meta(&nested, spans, target, AttrScope::Scoped)
            } else {
                validate_inactive_struct_option(&nested)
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
                #[cfg(any(feature = "with", feature = "builder"))]
                {
                    self.into = IntoPolicy::Into;
                }
            }
            "exact" => {
                set_once(&mut spans.into, span, "into/exact")?;
                #[cfg(any(feature = "with", feature = "builder"))]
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
                #[cfg(any(feature = "with", feature = "builder"))]
                {
                    self.bool_policy = BoolPolicy::Flag;
                }
            }
            "bool_param" => {
                set_once(&mut spans.bool_policy, span, "flag/bool_param")?;
                #[cfg(any(feature = "with", feature = "builder"))]
                {
                    self.bool_policy = BoolPolicy::Param;
                }
            }
            "no_bool_setter" => {
                set_once(&mut spans.no_bool_setter, span, "no_bool_setter")?;
                #[cfg(any(feature = "with", feature = "builder"))]
                {
                    self.bool_setter = BoolSetterPolicy::Omit;
                }
            }
            "const" | "const_fn" => {
                set_once(&mut spans.const_fn, span, "const/const_fn")?;
                #[cfg(any(feature = "with", feature = "builder"))]
                {
                    self.const_mode = ConstMode::Const;
                }
            }
            "nested" => {
                set_once(&mut spans.struct_nested, span, "nested")?;
                #[cfg(feature = "with")]
                {
                    self.nested_default = NestedDefault::Nested;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn apply_getter_policy(
        &mut self,
        key: &str,
        meta: &ParseNestedMeta<'_>,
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
            "suffix" => {
                set_once(&mut spans.suffix, span, "suffix")?;
                let lit: LitStr = meta.value()?.parse()?;
                #[cfg(feature = "getters")]
                {
                    let text = lit.value();
                    validate_suffix(&text, lit.span())?;
                    self.suffix = (!text.is_empty()).then_some(text);
                }
                #[cfg(not(feature = "getters"))]
                let _ = lit;
            }
            _ => {}
        }
        Ok(())
    }

    fn apply_builder_option(
        &mut self,
        key: &str,
        meta: &ParseNestedMeta<'_>,
        span: Span,
        spans: &mut StructSpans,
    ) -> Result<()> {
        match key {
            "builder_name" | "state_mod" | "start_fn" | "finish_fn" | "to_builder_fn" => {
                self.apply_builder_ident_option(key, meta, span, spans)?;
            }
            "no_to_builder" => {
                set_once(&mut spans.to_builder, span, "to_builder_fn/no_to_builder")?;
                #[cfg(feature = "builder")]
                {
                    self.to_builder_mode = ToBuilderMode::Omit;
                }
            }
            "overwritable" => {
                set_once(&mut spans.overwritable, span, "overwritable")?;
                #[cfg(feature = "builder")]
                {
                    self.overwrite = OverwritePolicy::Overwritable;
                }
            }
            "getter" => {
                set_once(&mut spans.builder_getter, span, "getter/no_getter")?;
                #[cfg(feature = "builder")]
                {
                    self.builder_getter = BuilderGetterDefault::Enabled;
                }
            }
            "no_getter" => {
                set_once(&mut spans.builder_getter, span, "getter/no_getter")?;
                #[cfg(feature = "builder")]
                {
                    self.builder_getter = BuilderGetterDefault::Disabled;
                }
            }
            "derive" => {
                #[cfg(feature = "builder")]
                parse_derive_list(meta, &mut self.builder_derives)?;
                #[cfg(not(feature = "builder"))]
                skip_meta(meta)?;
            }
            "default_impl" => {
                set_once(&mut spans.default_impl, span, "default_impl")?;
                #[cfg(feature = "builder")]
                {
                    self.default_impl = DefaultImplMode::DeriveFromBuilder;
                }
            }
            "crate" => {
                set_once(&mut spans.crate_path, span, "crate")?;
                let path: Path = meta.value()?.parse()?;
                #[cfg(feature = "builder")]
                {
                    self.crate_path = Some(path);
                }
                #[cfg(not(feature = "builder"))]
                let _ = path;
            }
            _ => {}
        }
        Ok(())
    }

    fn apply_builder_ident_option(
        &mut self,
        key: &str,
        meta: &ParseNestedMeta<'_>,
        span: Span,
        spans: &mut StructSpans,
    ) -> Result<()> {
        let group = if key == "to_builder_fn" { "to_builder_fn/no_to_builder" } else { key };
        let slot = match key {
            "builder_name" => &mut spans.builder_name,
            "state_mod" => &mut spans.state_mod,
            "start_fn" => &mut spans.start_fn,
            "finish_fn" => &mut spans.finish_fn,
            _ => &mut spans.to_builder,
        };
        set_once(slot, span, group)?;
        let parsed = parse_ident_lit(meta, key)?;
        #[cfg(feature = "builder")]
        match key {
            "builder_name" => self.builder_name = Some(parsed),
            "state_mod" => self.state_mod = Some(parsed),
            "start_fn" => self.start_fn = Some(parsed),
            "finish_fn" => self.finish_fn = Some(parsed),
            _ => self.to_builder_fn = Some(parsed),
        }
        #[cfg(not(feature = "builder"))]
        let _ = parsed;
        Ok(())
    }
}

fn prefix_slot(
    spans: &mut StructSpans,
    scope: AttrScope,
    target: DeriveTarget,
) -> &mut Option<Span> {
    match (scope, matches_builder(target)) {
        (AttrScope::Scoped, true) => &mut spans.scoped_prefix,
        (AttrScope::TopLevel, _) | (AttrScope::Scoped, false) => &mut spans.top_level_prefix,
    }
}
