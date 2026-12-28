//! Builder plan for structs and functions.

mod collect;
mod validate;

use std::collections::BTreeSet;

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::token::Async;
use syn::{
    Attribute, DeriveInput, Expr, Generics, Ident, Lifetime, Pat, Path as RustPath, Result,
    ReturnType, Safety, Stmt, Type, Visibility, parse_str,
};

use self::collect::collect_struct_fields;
#[cfg(test)]
pub(super) use self::collect::unique_storage_ident;
pub(crate) use self::collect::{build_field_spec, build_start_fn_spec};
use self::validate::{validate_const_builder, validate_method_collisions};
use crate::attr::{
    BuilderDerives, BuilderGetterConfig, BuilderGetterDefault, BuilderGetterToggle, ConstMode,
    DefaultFallback, DefaultImplMode, DeriveTarget, EachSpec, FieldOptions, IntoFutureMode,
    IntoPolicy, OverwritePolicy, ParamMut, PrefixPolicy, StructOptions, ToBuilderMode,
    deprecated_attrs, named_fields, raw_stem,
};
use crate::case::to_snake_case;
use crate::config::CrateConfig;
use crate::defaults::naming;
use crate::error::MacroError;
use crate::setter::{Conversion, SetterStrategy};

/// Rule used for one field when finalizing the builder.
pub(crate) enum FieldRequirement {
    /// Must be set before finishing.
    Required,
    /// `Option<T>` defaults to `None`.
    OptionNone,
    /// `bool` flag defaults to `false`.
    BoolFalse,
    /// Uses `Default::default()` when unset.
    TraitDefault,
    /// Runs an expr when unset.
    DefaultExpr(Box<Expr>),
}

/// Whether a borrowed receiver's lifetime came from Rust elision (`&self` /
/// `&'_ self`) or an explicit user lifetime (`&'a self`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReceiverLifetimeMode {
    Explicit,
    Elided,
}

/// Receiver captured by an inherent or trait method builder.
pub(crate) enum ReceiverSpec {
    Ref {
        lifetime: Lifetime,
        lifetime_mode: ReceiverLifetimeMode,
        self_ty: Type,
    },
    RefMut {
        lifetime: Lifetime,
        lifetime_mode: ReceiverLifetimeMode,
        self_ty: Type,
    },
    Owned {
        self_ty: Type,
    },
    Typed {
        orig_ty: Box<Type>,
        storage_ty: Box<Type>,
    },
}

impl ReceiverSpec {
    pub(crate) fn storage_tokens(&self) -> TokenStream {
        match self {
            Self::Ref {
                lifetime,
                lifetime_mode: _,
                self_ty,
            } => quote! { &#lifetime #self_ty },
            Self::RefMut {
                lifetime,
                lifetime_mode: _,
                self_ty,
            } => quote! { &#lifetime mut #self_ty },
            Self::Owned { self_ty } => quote! { #self_ty },
            Self::Typed {
                orig_ty: _,
                storage_ty,
            } => quote! { #storage_ty },
        }
    }

    pub(crate) fn elidable_lifetime(&self) -> Option<&Lifetime> {
        match self {
            Self::Ref {
                lifetime,
                lifetime_mode: ReceiverLifetimeMode::Elided,
                self_ty: _,
            }
            | Self::RefMut {
                lifetime,
                lifetime_mode: ReceiverLifetimeMode::Elided,
                self_ty: _,
            } => Some(lifetime),
            Self::Ref {
                lifetime: _,
                lifetime_mode: ReceiverLifetimeMode::Explicit,
                self_ty: _,
            }
            | Self::RefMut {
                lifetime: _,
                lifetime_mode: ReceiverLifetimeMode::Explicit,
                self_ty: _,
            }
            | Self::Owned { self_ty: _ }
            | Self::Typed {
                orig_ty: _,
                storage_ty: _,
            } => None,
        }
    }

    pub(crate) fn start_param(&self, elide_lifetime: Option<&Lifetime>) -> TokenStream {
        match self {
            Self::Ref {
                lifetime,
                lifetime_mode: _,
                self_ty: _,
            } if elide_lifetime == Some(lifetime) => quote! { &self },
            Self::Ref {
                lifetime,
                lifetime_mode: _,
                self_ty: _,
            } => quote! { &#lifetime self },
            Self::RefMut {
                lifetime,
                lifetime_mode: _,
                self_ty: _,
            } if elide_lifetime == Some(lifetime) => quote! { &mut self },
            Self::RefMut {
                lifetime,
                lifetime_mode: _,
                self_ty: _,
            } => quote! { &#lifetime mut self },
            Self::Owned { self_ty: _ } => quote! { self },
            Self::Typed {
                orig_ty,
                storage_ty: _,
            } => quote! { self: #orig_ty },
        }
    }
}

/// Metadata for a struct builder target.
pub(crate) struct StructTarget {
    pub(crate) target_name: Ident,
    pub(crate) to_builder_fn: Option<Ident>,
}

/// Metadata for a free function builder target.
pub(crate) struct FreeFnTarget {
    pub(crate) fn_name: Ident,
    pub(crate) asyncness: Option<Async>,
    pub(crate) safety: Safety,
    pub(crate) return_ty: ReturnType,
    pub(crate) must_use: Option<Attribute>,
    pub(crate) start_attrs: Vec<Attribute>,
    pub(crate) call_attrs: Vec<Attribute>,
    pub(crate) body_attrs: Vec<Attribute>,
    pub(crate) body_stmts: Vec<Stmt>,
    pub(crate) fn_docs: Vec<Attribute>,
}

/// Metadata for an inherent or trait `impl` method builder target.
pub(crate) struct ImplMethodTarget {
    pub(crate) self_ty: Type,
    pub(crate) impl_generics: Generics,
    pub(crate) call_trait_name: Option<Ident>,
    pub(crate) method_name: Ident,
    pub(crate) call_fn_name: Ident,
    pub(crate) method_generics: Generics,
    pub(crate) receiver: Option<ReceiverSpec>,
    pub(crate) asyncness: Option<Async>,
    pub(crate) safety: Safety,
    pub(crate) return_ty: ReturnType,
    pub(crate) must_use: Option<Attribute>,
    pub(crate) start_attrs: Vec<Attribute>,
    pub(crate) call_attrs: Vec<Attribute>,
    pub(crate) fn_docs: Vec<Attribute>,
}

/// Target shape built by a `BuilderSpec`.
pub(crate) enum BuilderTarget {
    Struct(StructTarget),
    FreeFn(Box<FreeFnTarget>),
    ImplMethod(Box<ImplMethodTarget>),
}

/// Positional field passed directly to `builder(...)` / `start_fn(...)`.
pub(crate) struct StartFnFieldSpec {
    pub(crate) ident: Ident,
    pub(crate) pat: Option<Pat>,
    pub(crate) param_index: usize,
    pub(crate) storage_ident: Ident,
    pub(crate) stem: String,
    pub(crate) ty: Type,
    pub(crate) conversion: Conversion,
    pub(crate) vis: Visibility,
    pub(crate) doc_lines: Vec<String>,
    pub(crate) cfg_attrs: Vec<Attribute>,
    pub(crate) deprecated_attrs: Vec<Attribute>,
    pub(crate) getter: Option<BuilderGetterConfig>,
    pub(crate) param_mut: ParamMut,
}

/// Plan for one typestate field or param on a builder.
pub(crate) struct BuilderFieldSpec {
    pub(crate) ident: Ident,
    pub(crate) pat: Option<Pat>,
    pub(crate) param_index: usize,
    pub(crate) param_mut: ParamMut,
    pub(crate) storage_ident: Ident,
    pub(crate) stem: String,
    pub(crate) prefix: PrefixPolicy,
    pub(crate) slot_ident: Ident,
    pub(crate) setter_state_ident: Ident,
    pub(crate) ty: Type,
    pub(crate) vis: Visibility,
    pub(crate) doc_lines: Vec<String>,
    pub(crate) cfg_attrs: Vec<Attribute>,
    pub(crate) deprecated_attrs: Vec<Attribute>,
    pub(crate) overwrite: OverwritePolicy,
    pub(crate) into_policy: IntoPolicy,
    pub(crate) setter: SetterStrategy,
    pub(crate) requirement: FieldRequirement,
    pub(crate) accumulators: Vec<EachSpec>,
    pub(crate) getter: Option<BuilderGetterConfig>,
}

impl BuilderFieldSpec {
    pub(crate) fn is_required(&self) -> bool {
        matches!(self.requirement, FieldRequirement::Required)
    }

    pub(crate) fn is_skipped(&self) -> bool {
        matches!(self.setter, SetterStrategy::Skip)
    }

    pub(crate) fn is_overwritable(&self) -> bool {
        self.overwrite == OverwritePolicy::Overwritable
    }

    pub(crate) fn effective_prefix<'a>(&'a self, struct_prefix: &'a PrefixPolicy) -> &'a str {
        self.prefix
            .layer_over(struct_prefix)
            .resolve(naming::BUILDER_PREFIX)
    }
}

/// Private mutable builder-local field declared with `#[bok(field)]`.
pub(crate) struct DirectFieldSpec {
    pub(crate) ident: Ident,
    pub(crate) ty: Type,
    pub(crate) init: DefaultFallback,
    pub(crate) vis: Visibility,
    pub(crate) doc_lines: Vec<String>,
    pub(crate) cfg_attrs: Vec<Attribute>,
    pub(crate) deprecated_attrs: Vec<Attribute>,
    pub(crate) getter: Option<BuilderGetterConfig>,
}

/// Tracks generated slot and storage identifiers so distinct fields never
/// collide.
#[derive(Default)]
pub(crate) struct BuilderNameTracker {
    pub(super) slots: BTreeSet<String>,
    pub(super) storage: BTreeSet<String>,
}

/// Full plan for one builder.
pub(crate) struct BuilderSpec {
    pub(crate) target: BuilderTarget,
    pub(crate) builder_name: Ident,
    pub(crate) state_mod: Ident,
    pub(crate) start_fn: Ident,
    pub(crate) finish_fn: Ident,
    pub(crate) setter_prefix: PrefixPolicy,
    pub(crate) getter_prefix: PrefixPolicy,
    pub(crate) vis: Visibility,
    pub(crate) cfg_attrs: Vec<Attribute>,
    pub(crate) deprecated_attrs: Vec<Attribute>,
    pub(crate) generics: Generics,
    pub(crate) crate_path: RustPath,
    pub(crate) const_mode: ConstMode,
    pub(crate) default_impl: DefaultImplMode,
    pub(crate) builder_derives: BuilderDerives,
    pub(crate) into_future: Option<IntoFutureMode>,
    pub(crate) extra_copy: BTreeSet<String>,
    pub(crate) dep_track: TokenStream,
    pub(crate) start_fn_fields: Vec<StartFnFieldSpec>,
    pub(crate) direct_fields: Vec<DirectFieldSpec>,
    pub(crate) fields: Vec<BuilderFieldSpec>,
}

impl BuilderSpec {
    /// Parses and validates a `#[derive(bok::Builder)]` struct.
    pub(crate) fn from_derive(parsed: &DeriveInput, config: &CrateConfig) -> Result<Self> {
        let struct_opts = StructOptions::parse(&parsed.attrs, DeriveTarget::Builder, config)?;
        let raw_fields = named_fields(parsed, "Builder")?;
        let target_name = parsed.ident.clone();
        let builder_name = struct_opts.builder_name.clone().unwrap_or_else(|| {
            format_ident!(
                "{target_name}{}",
                naming::BUILDER_SUFFIX,
                span = target_name.span()
            )
        });
        let state_mod = struct_opts.state_mod.clone().unwrap_or_else(|| {
            let snake = to_snake_case(&raw_stem(&target_name));
            format_ident!(
                "{snake}{}",
                naming::STATE_MOD_SUFFIX,
                span = target_name.span()
            )
        });
        let start_fn = struct_opts
            .start_fn
            .clone()
            .unwrap_or_else(|| Ident::new(naming::START_FN, target_name.span()));
        let finish_fn = struct_opts
            .finish_fn
            .clone()
            .unwrap_or_else(|| Ident::new(naming::FINISH_FN, target_name.span()));
        let to_builder_fn = match struct_opts.to_builder_mode {
            ToBuilderMode::Omit => None,
            ToBuilderMode::Emit => Some(
                struct_opts
                    .to_builder_fn
                    .clone()
                    .unwrap_or_else(|| Ident::new(naming::TO_BUILDER_FN, target_name.span())),
            ),
        };
        let vis = struct_opts
            .vis
            .clone()
            .unwrap_or_else(|| parsed.vis.clone());
        let crate_path = resolve_crate_path(&struct_opts)?;

        let (start_fn_fields, direct_fields, fields) =
            collect_struct_fields(&raw_fields, &struct_opts, &vis)?;

        let spec = Self {
            target: BuilderTarget::Struct(StructTarget {
                target_name,
                to_builder_fn,
            }),
            builder_name,
            state_mod,
            start_fn,
            finish_fn,
            setter_prefix: struct_opts.prefix,
            getter_prefix: struct_opts.builder_getter_prefix,
            vis,
            cfg_attrs: Vec::new(),
            deprecated_attrs: deprecated_attrs(&parsed.attrs),
            generics: parsed.generics.clone(),
            crate_path,
            const_mode: struct_opts.const_mode,
            default_impl: struct_opts.default_impl,
            builder_derives: struct_opts.builder_derives,
            into_future: None,
            extra_copy: config.copy_idents.clone(),
            dep_track: config.dep_track(),
            start_fn_fields,
            direct_fields,
            fields,
        };
        spec.validate_const_and_defaults()?;
        spec.validate_method_collisions()?;
        Ok(spec)
    }

    pub(crate) fn validate_method_collisions(&self) -> Result<()> {
        validate_method_collisions(self)
    }

    pub(crate) fn validate_const_and_defaults(&self) -> Result<()> {
        if self.default_impl == DefaultImplMode::Emit {
            if !self.start_fn_fields.is_empty() {
                return Err(MacroError::InvalidUsage {
                    message: String::from(
                        "`#[bok(default)]` cannot be used when the builder has `#[bok(start_fn)]` fields",
                    ),
                    help: None,
                    span: self.builder_name.span(),
                }
                .into());
            }
            if let Some(req) = self.fields.iter().find(|field| field.is_required()) {
                return Err(MacroError::InvalidUsage {
                    message: format!(
                        "`#[bok(default)]` requires every field to have a default or be optional; `{}` is required",
                        req.ident
                    ),
                    help: None,
                    span: req.ident.span(),
                }
                .into());
            }
        }
        if self.const_mode.is_const() {
            validate_const_builder(self)?;
        }
        Ok(())
    }

    pub(crate) fn emits_all_set(&self) -> bool {
        matches!(
            &self.target,
            BuilderTarget::Struct(StructTarget {
                target_name: _,
                to_builder_fn: Some(_),
            })
        )
    }

    pub(crate) fn receiver(&self) -> Option<&ReceiverSpec> {
        match &self.target {
            BuilderTarget::ImplMethod(method) => method.receiver.as_ref(),
            BuilderTarget::Struct(_) | BuilderTarget::FreeFn(_) => None,
        }
    }

    pub(crate) fn target_label(&self) -> String {
        match &self.target {
            BuilderTarget::Struct(target) => format!("[`{}`]", target.target_name),
            BuilderTarget::FreeFn(target) => format!("`{}`", target.fn_name),
            BuilderTarget::ImplMethod(target) => format!("`{}`", target.method_name),
        }
    }

    /// Resolves the effective getter prefix for one builder getter config.
    pub(crate) fn effective_getter_prefix<'a>(&'a self, cfg: &'a BuilderGetterConfig) -> &'a str {
        cfg.prefix
            .layer_over(&self.getter_prefix)
            .resolve(naming::BUILDER_GETTER_PREFIX)
    }
}

/// Resolves the `bok` crate path from options or built-in defaults.
pub(crate) fn resolve_crate_path(opts: &StructOptions) -> Result<RustPath> {
    if let Some(path) = &opts.crate_path {
        return Ok(path.clone());
    }
    parse_str(naming::CRATE_PATH).map_err(|err| {
        MacroError::InvalidUsage {
            message: format!("invalid default crate path `{}`: {err}", naming::CRATE_PATH),
            help: None,
            span: Span::call_site(),
        }
        .into()
    })
}

/// Resolves whether a field emits a builder getter and with what config.
pub(crate) fn resolve_builder_getter(
    struct_opts: &StructOptions,
    field_opts: &FieldOptions,
) -> Option<BuilderGetterConfig> {
    match field_opts.builder_getter.get() {
        Some(BuilderGetterToggle::Enabled(cfg)) => Some(cfg.clone()),
        Some(BuilderGetterToggle::Disabled) => None,
        None => match struct_opts.builder_getter {
            BuilderGetterDefault::Enabled => Some(BuilderGetterConfig::default()),
            BuilderGetterDefault::Disabled => None,
        },
    }
}
