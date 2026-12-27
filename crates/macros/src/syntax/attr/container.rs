//! Resolved container options built by exhaustive pattern matching over
//! [`StructAttr`] and [`FnBuilderAttr`], layered over [`CrateConfig`].

mod slots;

#[cfg(feature = "builder")]
use proc_macro2::TokenStream;
#[cfg(feature = "builder")]
use syn::parse::Parser;
#[cfg(feature = "builder")]
use syn::punctuated::Punctuated;
#[cfg(feature = "builder")]
use syn::spanned::Spanned;
use syn::{Attribute, Result, Visibility};
#[cfg(feature = "builder")]
use syn::{Ident, Meta, Path as RustPath, Token};

use self::slots::ContainerSlots;
#[cfg(feature = "getter")]
use super::generated::struct_grammar::GetterStructAttr;
use super::generated::struct_grammar::StructAttr;
#[cfg(feature = "with")]
use super::generated::struct_grammar::WithStructAttr;
#[cfg(feature = "builder")]
use super::generated::struct_grammar::{BuilderStructAttr, FnBuilderAttr};
#[cfg(feature = "builder")]
use super::matches_builder;
#[cfg(feature = "getter")]
use super::matches_getter;
#[cfg(feature = "with")]
use super::matches_with;
use super::parse::parse_bok_attrs;
#[cfg(feature = "with")]
use super::policies::NestedDefault;
use super::policies::PrefixPolicy;
#[cfg(any(feature = "with", feature = "builder"))]
use super::policies::{BoolPolicy, ConstMode, IntoPolicy};
#[cfg(feature = "builder")]
use super::policies::{
    BuilderDerives, BuilderGetterDefault, DefaultImplMode, IntoFutureMode, OverwritePolicy,
    ToBuilderMode,
};
#[cfg(feature = "getter")]
use super::policies::{GetterReturn, MutPolicy};
use super::{DeriveTarget, FieldSelection};
use crate::config::CrateConfig;
#[cfg(feature = "builder")]
use crate::error::MacroError;
#[cfg(any(feature = "with", feature = "builder"))]
use crate::type_pattern::OnRule;

/// Parsed struct or function-builder options after layering [`CrateConfig`].
#[derive(Clone)]
pub(crate) struct StructOptions {
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) into: IntoPolicy,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) bool_policy: BoolPolicy,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) on_rules: Vec<OnRule>,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) const_mode: ConstMode,
    #[cfg(feature = "with")]
    pub(crate) nested_default: NestedDefault,
    #[cfg(feature = "getter")]
    pub(crate) getter_return: GetterReturn,
    #[cfg(feature = "getter")]
    pub(crate) mut_policy: MutPolicy,
    #[cfg(feature = "getter")]
    pub(crate) suffix: PrefixPolicy,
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
    pub(crate) builder_getter_prefix: PrefixPolicy,
    #[cfg(feature = "builder")]
    pub(crate) builder_derives: BuilderDerives,
    #[cfg(feature = "builder")]
    pub(crate) default_impl: DefaultImplMode,
    #[cfg(feature = "builder")]
    pub(crate) into_future: Option<IntoFutureMode>,
    #[cfg(feature = "builder")]
    pub(crate) crate_path: Option<RustPath>,
    pub(crate) prefix: PrefixPolicy,
    pub(crate) vis: Option<Visibility>,
    pub(crate) selection: FieldSelection,
}

impl StructOptions {
    /// Builds baseline options from crate-level `[package.metadata.bok]`.
    pub(crate) fn from_config(target: DeriveTarget, config: &CrateConfig) -> Self {
        #[cfg(any(feature = "with", feature = "builder"))]
        let into = match target {
            #[cfg(feature = "with")]
            DeriveTarget::With => config.with.into.unwrap_or_default(),
            #[cfg(feature = "builder")]
            DeriveTarget::Builder => config.builder.into.unwrap_or_default(),
            #[cfg(feature = "getter")]
            DeriveTarget::Getter => IntoPolicy::default(),
        };
        #[cfg(any(feature = "with", feature = "builder"))]
        let bool_policy = match target {
            #[cfg(feature = "with")]
            DeriveTarget::With => config.with.bool_policy.unwrap_or_default(),
            #[cfg(feature = "builder")]
            DeriveTarget::Builder => config.builder.bool_policy.unwrap_or_default(),
            #[cfg(feature = "getter")]
            DeriveTarget::Getter => BoolPolicy::default(),
        };
        #[cfg(any(feature = "with", feature = "builder"))]
        let const_mode = match target {
            #[cfg(feature = "with")]
            DeriveTarget::With => config.with.const_mode.unwrap_or_default(),
            #[cfg(feature = "builder")]
            DeriveTarget::Builder => config.builder.const_mode.unwrap_or_default(),
            #[cfg(feature = "getter")]
            DeriveTarget::Getter => ConstMode::default(),
        };
        let prefix = match target {
            #[cfg(feature = "with")]
            DeriveTarget::With => config.with.prefix.clone(),
            #[cfg(feature = "getter")]
            DeriveTarget::Getter => config.getter.prefix.clone(),
            #[cfg(feature = "builder")]
            DeriveTarget::Builder => config.builder.setter_prefix.clone(),
        };
        Self {
            #[cfg(any(feature = "with", feature = "builder"))]
            into,
            #[cfg(any(feature = "with", feature = "builder"))]
            bool_policy,
            #[cfg(any(feature = "with", feature = "builder"))]
            on_rules: Vec::new(),
            #[cfg(any(feature = "with", feature = "builder"))]
            const_mode,
            #[cfg(feature = "with")]
            nested_default: config.with.nested.unwrap_or_default(),
            #[cfg(feature = "getter")]
            getter_return: config.getter.getter_return.unwrap_or_default(),
            #[cfg(feature = "getter")]
            mut_policy: config.getter.mut_policy.unwrap_or_default(),
            #[cfg(feature = "getter")]
            suffix: config.getter.suffix.clone(),
            #[cfg(feature = "builder")]
            builder_name: None,
            #[cfg(feature = "builder")]
            state_mod: None,
            #[cfg(feature = "builder")]
            start_fn: None,
            #[cfg(feature = "builder")]
            finish_fn: None,
            #[cfg(feature = "builder")]
            to_builder_fn: None,
            #[cfg(feature = "builder")]
            to_builder_mode: config.builder.to_builder.unwrap_or_default(),
            #[cfg(feature = "builder")]
            overwrite: config.builder.overwrite.unwrap_or_default(),
            #[cfg(feature = "builder")]
            builder_getter: config.builder.getter.unwrap_or_default(),
            #[cfg(feature = "builder")]
            builder_getter_prefix: config.builder.getter_prefix.clone(),
            #[cfg(feature = "builder")]
            builder_derives: BuilderDerives::default(),
            #[cfg(feature = "builder")]
            default_impl: config.builder.default_impl.unwrap_or(DefaultImplMode::Omit),
            #[cfg(feature = "builder")]
            into_future: None,
            #[cfg(feature = "builder")]
            crate_path: config.parsed_crate_path(),
            prefix,
            vis: None,
            selection: FieldSelection::All,
        }
    }

    /// Parses struct-level `#[bok(...)]` attributes layered over `config`.
    pub(crate) fn parse(
        attrs: &[Attribute],
        target: DeriveTarget,
        config: &CrateConfig,
    ) -> Result<Self> {
        let mut options = Self::from_config(target, config);
        let mut slots = ContainerSlots::default();
        for clause in parse_bok_attrs::<StructAttr>(attrs)? {
            Self::apply_struct_attr(clause, &mut slots, target)?;
        }
        slots.commit_into(&mut options);
        Ok(options)
    }

    /// Parses `#[bok::builder(...)]` options layered over `config`.
    #[cfg(feature = "builder")]
    pub(crate) fn parse_fn_builder(tokens: TokenStream, config: &CrateConfig) -> Result<Self> {
        let mut options = Self::from_config(DeriveTarget::Builder, config);
        if tokens.is_empty() {
            return Ok(options);
        }
        let clauses = Punctuated::<FnBuilderAttr, Token![,]>::parse_terminated.parse2(tokens)?;
        let mut slots = ContainerSlots::default();
        for clause in clauses {
            Self::apply_fn_attr(clause, &mut slots)?;
        }
        slots.commit_into(&mut options);
        Ok(options)
    }

    /// Parses method-level `#[builder(...)]` options on top of `base`.
    #[cfg(feature = "builder")]
    pub(crate) fn parse_method_attr(attr: &Attribute, base: &Self) -> Result<Self> {
        let mut options = base.clone();
        match &attr.meta {
            Meta::Path(_) => Ok(options),
            Meta::List(_) => {
                let clauses =
                    attr.parse_args_with(Punctuated::<FnBuilderAttr, Token![,]>::parse_terminated)?;
                let mut slots = ContainerSlots::default();
                for clause in clauses {
                    Self::apply_fn_attr(clause, &mut slots)?;
                }
                slots.commit_into(&mut options);
                Ok(options)
            }
            Meta::NameValue(_) => Err(MacroError::InvalidUsage {
                message: String::from("expected `#[builder]` or `#[builder(...)]`"),
                help: None,
                span: attr.span(),
            }
            .into()),
        }
    }

    fn apply_struct_attr(
        attr: StructAttr,
        slots: &mut ContainerSlots,
        target: DeriveTarget,
    ) -> Result<()> {
        match attr {
            StructAttr::Common(atom) => slots.apply_common(atom),
            #[cfg(any(feature = "with", feature = "builder"))]
            StructAttr::Input(atom) => slots.apply_input(atom),
            #[cfg(any(feature = "with", feature = "builder"))]
            StructAttr::Bool(atom) => slots.apply_bool(atom),
            #[cfg(any(
                feature = "with",
                feature = "builder",
                feature = "defaults-toml",
                feature = "defaults-yaml"
            ))]
            StructAttr::Const(atom) => slots.apply_const(atom),
            #[cfg(any(
                feature = "builder",
                feature = "defaults-toml",
                feature = "defaults-yaml",
                feature = "partial"
            ))]
            StructAttr::DefaultImpl(atom) => slots.apply_default_impl(atom),
            #[cfg(feature = "getter")]
            StructAttr::View(atom) => slots.apply_view(atom),
            #[cfg(feature = "getter")]
            StructAttr::Mut(atom) => slots.apply_mut(atom),
            #[cfg(feature = "with")]
            StructAttr::Nested(atom) => slots.apply_nested(atom),
            #[cfg(feature = "builder")]
            StructAttr::Naming(naming) => slots.apply_naming(naming),
            #[cfg(feature = "builder")]
            StructAttr::ToBuilder(atom) => slots.apply_to_builder(atom),
            #[cfg(feature = "builder")]
            StructAttr::Overwrite(atom) => slots.apply_overwrite(atom),
            #[cfg(feature = "builder")]
            StructAttr::Derive(derives) => {
                slots.merge_derives(derives);
                Ok(())
            }
            #[cfg(any(feature = "with", feature = "builder"))]
            StructAttr::On(rule) => {
                slots.push_on_rule(*rule);
                Ok(())
            }
            #[cfg(feature = "with")]
            StructAttr::WithScope(clauses) if matches_with(target) => {
                for clause in clauses {
                    Self::apply_with_attr(clause, slots)?;
                }
                Ok(())
            }
            #[cfg(feature = "getter")]
            StructAttr::GetterScope(clauses) if matches_getter(target) => {
                for clause in clauses {
                    Self::apply_getter_attr(clause, slots)?;
                }
                Ok(())
            }
            #[cfg(feature = "builder")]
            StructAttr::BuilderScope(clauses) if matches_builder(target) => {
                for clause in clauses {
                    Self::apply_builder_attr(clause, slots)?;
                }
                Ok(())
            }
            #[cfg(feature = "with")]
            StructAttr::WithScope(_) => Ok(()),
            #[cfg(feature = "getter")]
            StructAttr::GetterScope(_) => Ok(()),
            #[cfg(feature = "builder")]
            StructAttr::BuilderScope(_) => Ok(()),
            #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
            StructAttr::Defaults(_) | StructAttr::DefaultsScope(_) => Ok(()),
            #[cfg(feature = "partial")]
            StructAttr::PartialScope(_) => Ok(()),
            #[cfg(not(all(
                feature = "with",
                feature = "getter",
                feature = "builder",
                feature = "partial",
                any(feature = "defaults-toml", feature = "defaults-yaml")
            )))]
            StructAttr::Inactive => Ok(()),
        }
    }

    #[cfg(feature = "with")]
    fn apply_with_attr(clause: WithStructAttr, slots: &mut ContainerSlots) -> Result<()> {
        match clause {
            WithStructAttr::Common(atom) => slots.apply_common(atom),
            WithStructAttr::Selection(atom) => slots.apply_selection(atom),
            WithStructAttr::Input(atom) => slots.apply_input(atom),
            WithStructAttr::Bool(atom) => slots.apply_bool(atom),
            WithStructAttr::Const(atom) => slots.apply_const(atom),
            WithStructAttr::Affix(atom) => slots.apply_affix(atom),
            WithStructAttr::Nested(atom) => slots.apply_nested(atom),
            WithStructAttr::On(rule) => {
                slots.push_on_rule(*rule);
                Ok(())
            }
        }
    }

    #[cfg(feature = "getter")]
    fn apply_getter_attr(clause: GetterStructAttr, slots: &mut ContainerSlots) -> Result<()> {
        match clause {
            GetterStructAttr::Common(atom) => slots.apply_common(atom),
            GetterStructAttr::Selection(atom) => slots.apply_selection(atom),
            GetterStructAttr::View(atom) => slots.apply_view(atom),
            GetterStructAttr::Mut(atom) => slots.apply_mut(atom),
            GetterStructAttr::Affix(atom) => slots.apply_affix(atom),
            GetterStructAttr::Suffix(atom) => slots.apply_suffix(atom),
        }
    }

    #[cfg(feature = "builder")]
    fn apply_builder_attr(clause: BuilderStructAttr, slots: &mut ContainerSlots) -> Result<()> {
        match clause {
            BuilderStructAttr::Common(atom) => slots.apply_common(atom),
            BuilderStructAttr::Selection(atom) => slots.apply_selection(atom),
            BuilderStructAttr::Input(atom) => slots.apply_input(atom),
            BuilderStructAttr::Bool(atom) => slots.apply_bool(atom),
            BuilderStructAttr::Const(atom) => slots.apply_const(atom),
            BuilderStructAttr::DefaultImpl(atom) => slots.apply_default_impl(atom),
            BuilderStructAttr::Affix(atom) => slots.apply_builder_affix(atom),
            BuilderStructAttr::Naming(naming) => slots.apply_naming(naming),
            BuilderStructAttr::ToBuilder(atom) => slots.apply_to_builder(atom),
            BuilderStructAttr::Overwrite(atom) => slots.apply_overwrite(atom),
            BuilderStructAttr::Getter(atom) => slots.apply_builder_getter(atom),
            BuilderStructAttr::Derive(derives) => {
                slots.merge_derives(derives);
                Ok(())
            }
            BuilderStructAttr::On(rule) => {
                slots.push_on_rule(*rule);
                Ok(())
            }
        }
    }

    #[cfg(feature = "builder")]
    fn apply_fn_attr(clause: FnBuilderAttr, slots: &mut ContainerSlots) -> Result<()> {
        match clause {
            FnBuilderAttr::Common(atom) => slots.apply_common(atom),
            FnBuilderAttr::Input(atom) => slots.apply_input(atom),
            FnBuilderAttr::Bool(atom) => slots.apply_bool(atom),
            FnBuilderAttr::Const(atom) => slots.apply_const(atom),
            FnBuilderAttr::Affix(atom) => slots.apply_builder_affix(atom),
            FnBuilderAttr::Naming(naming) => slots.apply_naming(naming),
            FnBuilderAttr::Overwrite(atom) => slots.apply_overwrite(atom),
            FnBuilderAttr::Getter(atom) => slots.apply_builder_getter(atom),
            FnBuilderAttr::Derive(derives) => {
                slots.merge_derives(derives);
                Ok(())
            }
            FnBuilderAttr::IntoFuture(mode, span) => slots.apply_into_future(mode, span),
            FnBuilderAttr::On(rule) => {
                slots.push_on_rule(*rule);
                Ok(())
            }
        }
    }
}
