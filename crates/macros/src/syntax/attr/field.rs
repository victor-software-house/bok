//! Resolved field and function-parameter options built by exhaustive pattern
//! matching over [`FieldAttr`] and [`BuilderFieldAttr`].

#[cfg(any(
    feature = "with",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use proc_macro2::Span;
#[cfg(any(
    feature = "with",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use syn::ExprClosure;
use syn::{Attribute, Result, Visibility};

#[cfg(any(feature = "with", feature = "builder"))]
use super::complex::conv_from_map_closure;
#[cfg(any(feature = "with", feature = "getter"))]
use super::generated::atoms::AffixAtom;
#[cfg(feature = "with")]
use super::generated::atoms::ConstAtom;
#[cfg(any(feature = "with", feature = "builder"))]
use super::generated::atoms::{BoolAtom, FieldConvAtom, InputConvAtom};
#[cfg(feature = "builder")]
use super::generated::atoms::{FieldGetterAtom, OverwriteAtom, SetterAffixAtom};
#[cfg(feature = "getter")]
use super::generated::atoms::{GetterViewAtom, MutAtom, SuffixAtom};
#[cfg(feature = "builder")]
use super::generated::field_grammar::BuilderFieldAttr;
use super::generated::field_grammar::FieldAttr;
#[cfg(feature = "getter")]
use super::generated::field_grammar::GetterFieldAttr;
#[cfg(feature = "with")]
use super::generated::field_grammar::WithFieldAttr;
#[cfg(feature = "builder")]
use super::matches_builder;
#[cfg(feature = "getter")]
use super::matches_getter;
#[cfg(feature = "with")]
use super::matches_with;
use super::parse::{AttrSlot, parse_bok_attrs};
#[cfg(feature = "with")]
use super::policies::ConstMode;
#[cfg(any(
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use super::policies::DefaultFallback;
use super::policies::PrefixPolicy;
#[cfg(any(feature = "with", feature = "builder"))]
use super::policies::{BoolPolicy, EachSpec, FieldConv, IntoPolicy};
#[cfg(feature = "builder")]
use super::policies::{BuilderGetterToggle, OverwritePolicy};
#[cfg(feature = "getter")]
use super::policies::{GetterReturn, MutPolicy};
use super::{DeriveTarget, FieldMarkState};
#[cfg(any(feature = "with", feature = "builder"))]
use crate::error::MacroError;

/// Custom setter mode on a field.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone)]
pub(crate) enum FieldMode {
    /// Update a nested field with `FnOnce(T) -> T`.
    Nested,
    /// Build a list or map from `IntoIterator` (honoring `into`/`exact`/smart).
    Iter,
    /// Apply `try_into`, `from_str`, `clone`, or `map = |...| ...`.
    Conv(Box<FieldConv>),
}

/// Parsed field options for one derive using atomic [`AttrSlot`] slots.
#[derive(Clone, Default)]
pub(crate) struct FieldOptions {
    pub(crate) skip: AttrSlot<()>,
    pub(crate) mark: FieldMarkState,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) into: AttrSlot<IntoPolicy>,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) bool_policy: AttrSlot<BoolPolicy>,
    #[cfg(feature = "with")]
    pub(crate) const_mode: AttrSlot<ConstMode>,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) mode: AttrSlot<FieldMode>,
    #[cfg(feature = "with")]
    pub(crate) no_nested: AttrSlot<()>,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) accumulators: Vec<EachSpec>,
    #[cfg(feature = "getter")]
    pub(crate) getter_return: AttrSlot<GetterReturn>,
    #[cfg(feature = "getter")]
    pub(crate) mut_policy: AttrSlot<MutPolicy>,
    #[cfg(feature = "getter")]
    pub(crate) suffix: AttrSlot<PrefixPolicy>,
    pub(crate) prefix: AttrSlot<PrefixPolicy>,
    #[cfg(feature = "builder")]
    pub(crate) overwritable: AttrSlot<OverwritePolicy>,
    #[cfg(feature = "builder")]
    pub(crate) default: AttrSlot<DefaultFallback>,
    #[cfg(feature = "builder")]
    pub(crate) builder_field: AttrSlot<DefaultFallback>,
    #[cfg(feature = "builder")]
    pub(crate) start_fn: AttrSlot<()>,
    #[cfg(feature = "builder")]
    pub(crate) required: AttrSlot<()>,
    #[cfg(feature = "builder")]
    pub(crate) builder_getter: AttrSlot<BuilderGetterToggle>,
    pub(crate) rename: AttrSlot<String>,
    pub(crate) vis: AttrSlot<Visibility>,
}

#[cfg(any(feature = "with", feature = "builder"))]
const MODE_GROUP: &str = "nested/iter/try_into/from_str/clone/map";

impl FieldOptions {
    /// Returns the combined mark and skip state for [`super::FieldSelection`].
    pub(crate) fn mark_state(&self) -> FieldMarkState {
        FieldMarkState {
            skip_span: self.skip.span(),
            ..self.mark
        }
    }

    /// Parses `#[bok(...)]` on a struct field.
    pub(crate) fn parse(attrs: &[Attribute], target: DeriveTarget) -> Result<Self> {
        let mut options = Self::default();
        for clause in parse_bok_attrs::<FieldAttr>(attrs)? {
            options.apply_field_attr(clause, target)?;
        }
        #[cfg(any(feature = "with", feature = "builder"))]
        options.validate()?;
        Ok(options)
    }

    /// Parses `#[bok(...)]` on a `#[bok::builder]` function/method parameter.
    #[cfg(feature = "builder")]
    pub(crate) fn parse_fn_param(attrs: &[Attribute]) -> Result<Self> {
        let mut options = Self::default();
        for clause in parse_bok_attrs::<BuilderFieldAttr>(attrs)? {
            options.apply_builder_attr(clause)?;
        }
        options.validate()?;
        Ok(options)
    }

    #[cfg(any(feature = "with", feature = "builder"))]
    fn set_conv(&mut self, conv: FieldConv, span: Span) -> Result<()> {
        self.mode
            .set(FieldMode::Conv(Box::new(conv)), span, MODE_GROUP)
    }

    #[cfg(any(
        feature = "with",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    fn apply_map(&mut self, closure: ExprClosure, span: Span) -> Result<()> {
        #[cfg(any(feature = "with", feature = "builder"))]
        return self.set_conv(conv_from_map_closure(closure), span);
        #[cfg(not(any(feature = "with", feature = "builder")))]
        {
            let _ = (closure, span);
            Ok(())
        }
    }

    #[cfg(any(
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    fn apply_default_fallback(&mut self, fallback: DefaultFallback, span: Span) -> Result<()> {
        #[cfg(feature = "builder")]
        return self.default.set(fallback, span, "default");
        #[cfg(not(feature = "builder"))]
        {
            let _ = (fallback, span);
            Ok(())
        }
    }

    #[cfg(feature = "with")]
    fn apply_with_scope(&mut self, clauses: Vec<WithFieldAttr>) -> Result<()> {
        clauses
            .into_iter()
            .try_for_each(|c| self.apply_with_attr(c))
    }

    #[cfg(feature = "getter")]
    fn apply_getter_scope(&mut self, clauses: Vec<GetterFieldAttr>) -> Result<()> {
        clauses
            .into_iter()
            .try_for_each(|c| self.apply_getter_attr(c))
    }

    #[cfg(feature = "builder")]
    fn apply_builder_scope(&mut self, clauses: Vec<BuilderFieldAttr>) -> Result<()> {
        clauses
            .into_iter()
            .try_for_each(|c| self.apply_builder_attr(c))
    }

    fn apply_field_attr(&mut self, attr: FieldAttr, target: DeriveTarget) -> Result<()> {
        match attr {
            #[cfg(any(feature = "with", feature = "builder"))]
            FieldAttr::Nested(span) => self.mode.set(FieldMode::Nested, span, MODE_GROUP),
            #[cfg(all(
                not(any(feature = "with", feature = "builder")),
                any(feature = "defaults-toml", feature = "defaults-yaml")
            ))]
            FieldAttr::Nested(_) => Ok(()),
            #[cfg(any(feature = "with", feature = "builder"))]
            FieldAttr::Input(InputConvAtom(p, s)) => self.into.set(p, s, "into/exact"),
            #[cfg(any(feature = "with", feature = "builder"))]
            FieldAttr::Bool(BoolAtom(p, s)) => self.bool_policy.set(p, s, "flag/bool_param"),
            #[cfg(feature = "with")]
            FieldAttr::NoNested(span) => self.no_nested.set_flag(span, "no_nested"),
            #[cfg(any(feature = "with", feature = "builder"))]
            FieldAttr::Iter(span) => self.mode.set(FieldMode::Iter, span, MODE_GROUP),
            #[cfg(any(feature = "with", feature = "builder"))]
            FieldAttr::TryInto(span) => self.set_conv(FieldConv::TryInto, span),
            #[cfg(any(feature = "with", feature = "builder"))]
            FieldAttr::FromStr(span) => self.set_conv(FieldConv::FromStr, span),
            #[cfg(any(feature = "with", feature = "builder"))]
            FieldAttr::Clone(span) => self.set_conv(FieldConv::Clone, span),
            #[cfg(any(
                feature = "with",
                feature = "builder",
                feature = "defaults-toml",
                feature = "defaults-yaml"
            ))]
            FieldAttr::Map(closure, span) => self.apply_map(*closure, span),
            #[cfg(any(feature = "with", feature = "builder"))]
            FieldAttr::Each(spec) => {
                self.accumulators.push(spec);
                Ok(())
            }
            #[cfg(feature = "getter")]
            FieldAttr::View(GetterViewAtom(m, s)) => self.getter_return.set(m, s, "copy/ref/deref"),
            #[cfg(feature = "getter")]
            FieldAttr::Mut(MutAtom(p, s)) => self.mut_policy.set(p, s, "mut/no_mut"),
            #[cfg(feature = "builder")]
            FieldAttr::Overwrite(OverwriteAtom(p, s)) => {
                self.overwritable.set(p, s, "overwritable/no_overwritable")
            }
            #[cfg(any(
                feature = "builder",
                feature = "defaults-toml",
                feature = "defaults-yaml"
            ))]
            FieldAttr::Default(fb, span) => self.apply_default_fallback(fb, span),
            #[cfg(feature = "builder")]
            FieldAttr::DirectField(fb, span) if matches_builder(target) => {
                self.builder_field.set(fb, span, "field")
            }
            #[cfg(feature = "builder")]
            FieldAttr::StartFn(span) => self.start_fn.set_flag(span, "start_fn"),
            #[cfg(feature = "builder")]
            FieldAttr::Required(span) => self.required.set_flag(span, "required"),
            #[cfg(feature = "with")]
            FieldAttr::WithScope(xs, span) if matches_with(target) => {
                self.mark.record_scope(&xs, span);
                self.apply_with_scope(xs)
            }
            #[cfg(feature = "getter")]
            FieldAttr::GetterScope(xs, span) if matches_getter(target) => {
                self.mark.record_scope(&xs, span);
                self.apply_getter_scope(xs)
            }
            #[cfg(feature = "builder")]
            FieldAttr::BuilderScope(xs, span) if matches_builder(target) => {
                self.mark.record_scope(&xs, span);
                self.apply_builder_scope(xs)
            }
            #[cfg(feature = "builder")]
            FieldAttr::DirectField(_, _) | FieldAttr::BuilderScope(_, _) => Ok(()),
            #[cfg(feature = "with")]
            FieldAttr::WithScope(_, _) => Ok(()),
            #[cfg(feature = "getter")]
            FieldAttr::GetterScope(_, _) => Ok(()),
            #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
            FieldAttr::Key(_, _) | FieldAttr::Inline(_, _) | FieldAttr::DefaultsScope(_, _) => {
                Ok(())
            }
            #[cfg(feature = "partial")]
            FieldAttr::PartialScope(_, _) => Ok(()),
            #[cfg(not(all(
                feature = "with",
                feature = "getter",
                feature = "builder",
                feature = "partial",
                any(feature = "defaults-toml", feature = "defaults-yaml")
            )))]
            FieldAttr::Inactive => Ok(()),
        }
    }

    #[cfg(feature = "with")]
    fn apply_with_attr(&mut self, clause: WithFieldAttr) -> Result<()> {
        match clause {
            WithFieldAttr::Skip(span) => self.skip.set_flag(span, "skip"),
            WithFieldAttr::Input(InputConvAtom(policy, span)) => {
                self.into.set(policy, span, "into/exact")
            }
            WithFieldAttr::Bool(BoolAtom(policy, span)) => {
                self.bool_policy.set(policy, span, "flag/bool_param")
            }
            WithFieldAttr::Const(ConstAtom(mode, span)) => {
                self.const_mode.set(mode, span, "const/no_const")
            }
            WithFieldAttr::Nested(span) => self.mode.set(FieldMode::Nested, span, MODE_GROUP),
            WithFieldAttr::NoNested(span) => self.no_nested.set_flag(span, "no_nested"),
            WithFieldAttr::Iter(span) => self.mode.set(FieldMode::Iter, span, MODE_GROUP),
            WithFieldAttr::Conv(FieldConvAtom(conv, span)) => self.set_conv(conv, span),
            WithFieldAttr::Each(spec) => {
                self.accumulators.push(spec);
                Ok(())
            }
            WithFieldAttr::Affix(AffixAtom(policy, span)) => {
                self.prefix.set(policy, span, "prefix/no_prefix")
            }
            WithFieldAttr::Rename(stem, span) => self.rename.set(stem, span, "rename"),
            WithFieldAttr::Vis(vis, span) => self.vis.set(vis, span, "vis"),
        }
    }

    #[cfg(feature = "getter")]
    fn apply_getter_attr(&mut self, clause: GetterFieldAttr) -> Result<()> {
        match clause {
            GetterFieldAttr::Skip(span) => self.skip.set_flag(span, "skip"),
            GetterFieldAttr::View(GetterViewAtom(mode, span)) => {
                self.getter_return.set(mode, span, "copy/ref/deref")
            }
            GetterFieldAttr::Mut(MutAtom(policy, span)) => {
                self.mut_policy.set(policy, span, "mut/no_mut")
            }
            GetterFieldAttr::Affix(AffixAtom(policy, span)) => {
                self.prefix.set(policy, span, "prefix/no_prefix")
            }
            GetterFieldAttr::Suffix(SuffixAtom(policy, span)) => {
                self.suffix.set(policy, span, "suffix/no_suffix")
            }
            GetterFieldAttr::Rename(stem, span) => self.rename.set(stem, span, "rename"),
            GetterFieldAttr::Vis(vis, span) => self.vis.set(vis, span, "vis"),
        }
    }

    #[cfg(feature = "builder")]
    fn apply_builder_attr(&mut self, clause: BuilderFieldAttr) -> Result<()> {
        match clause {
            BuilderFieldAttr::Skip(span) => self.skip.set_flag(span, "skip"),
            BuilderFieldAttr::Input(InputConvAtom(policy, span)) => {
                self.into.set(policy, span, "into/exact")
            }
            BuilderFieldAttr::Bool(BoolAtom(policy, span)) => {
                self.bool_policy.set(policy, span, "flag/bool_param")
            }
            BuilderFieldAttr::Nested(span) => self.mode.set(FieldMode::Nested, span, MODE_GROUP),
            BuilderFieldAttr::Iter(span) => self.mode.set(FieldMode::Iter, span, MODE_GROUP),
            BuilderFieldAttr::Conv(FieldConvAtom(conv, span)) => self.set_conv(conv, span),
            BuilderFieldAttr::Each(spec) => {
                self.accumulators.push(spec);
                Ok(())
            }
            BuilderFieldAttr::SetterAffix(SetterAffixAtom(policy, span)) => {
                self.prefix
                    .set(policy, span, "setter_prefix/no_setter_prefix")
            }
            BuilderFieldAttr::Overwrite(OverwriteAtom(policy, span)) => {
                self.overwritable
                    .set(policy, span, "overwritable/no_overwritable")
            }
            BuilderFieldAttr::Default(fallback, span) => {
                self.default.set(fallback, span, "default")
            }
            BuilderFieldAttr::DirectField(fallback, span) => {
                self.builder_field.set(fallback, span, "field")
            }
            BuilderFieldAttr::StartFn(span) => self.start_fn.set_flag(span, "start_fn"),
            BuilderFieldAttr::Required(span) => self.required.set_flag(span, "required"),
            BuilderFieldAttr::Getter(FieldGetterAtom(toggle, span)) => {
                self.builder_getter.set(toggle, span, "getter/no_getter")
            }
            BuilderFieldAttr::Rename(stem, span) => self.rename.set(stem, span, "rename"),
            BuilderFieldAttr::Vis(vis, span) => self.vis.set(vis, span, "vis"),
        }
    }

    #[cfg(any(feature = "with", feature = "builder"))]
    fn validate(&self) -> Result<()> {
        if let (Some((mode, span)), Some(_)) = (self.mode.pair(), self.into.span()) {
            match mode {
                FieldMode::Nested => {
                    return Err(MacroError::Conflict {
                        left: "nested",
                        right: "into/exact",
                        span,
                    }
                    .into());
                }
                FieldMode::Conv(_) => {
                    return Err(MacroError::Conflict {
                        left: "try_into/from_str/clone/map",
                        right: "into/exact",
                        span,
                    }
                    .into());
                }
                FieldMode::Iter => {}
            }
        }
        if let (Some(_), Some(bool_span)) = (self.mode.span(), self.bool_policy.span()) {
            return Err(MacroError::Conflict {
                left: "flag/bool_param",
                right: MODE_GROUP,
                span: bool_span,
            }
            .into());
        }
        #[cfg(feature = "builder")]
        self.validate_builder_conflicts()?;
        Ok(())
    }

    #[cfg(feature = "builder")]
    fn validate_builder_conflicts(&self) -> Result<()> {
        if let Some(span) = self.builder_field.span() {
            let clash = [
                (self.skip.is_set(), "skip"),
                (self.default.is_set(), "default"),
                (self.overwritable.is_set(), "overwritable/no_overwritable"),
                (self.start_fn.is_set(), "start_fn"),
                (self.required.is_set(), "required"),
                (self.into.is_set(), "into/exact"),
                (self.bool_policy.is_set(), "flag/bool_param"),
                (self.mode.is_set(), MODE_GROUP),
                (!self.accumulators.is_empty(), "each"),
                (self.rename.is_set(), "rename"),
                (self.prefix.is_set(), "setter_prefix/no_setter_prefix"),
                (self.vis.is_set(), "vis"),
            ]
            .into_iter()
            .find_map(|(hit, label)| hit.then_some(label));
            if let Some(right) = clash {
                return Err(MacroError::Conflict {
                    left: "field",
                    right,
                    span,
                }
                .into());
            }
        }
        if let Some(span) = self.start_fn.span() {
            let clash = [
                (self.skip.is_set(), "skip"),
                (self.default.is_set(), "default"),
                (self.overwritable.is_set(), "overwritable/no_overwritable"),
                (self.bool_policy.is_set(), "flag/bool_param"),
                (self.mode.is_set(), MODE_GROUP),
                (!self.accumulators.is_empty(), "each"),
                (self.prefix.is_set(), "setter_prefix/no_setter_prefix"),
            ]
            .into_iter()
            .find_map(|(hit, label)| hit.then_some(label));
            if let Some(right) = clash {
                return Err(MacroError::Conflict {
                    left: "start_fn",
                    right,
                    span,
                }
                .into());
            }
        }
        if let Some(span) = self.required.span() {
            if self.default.is_set() {
                return Err(MacroError::Conflict {
                    left: "required",
                    right: "default",
                    span,
                }
                .into());
            }
            if self.skip.is_set() {
                return Err(MacroError::Conflict {
                    left: "required",
                    right: "skip",
                    span,
                }
                .into());
            }
        }
        Ok(())
    }
}
