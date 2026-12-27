//! Builder plan for structs and functions.

mod validate;

use std::collections::BTreeSet;

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::token::Async;
use syn::{
    Attribute, DeriveInput, Error, Expr, Field, Generics, Ident, Lifetime, Path, Result,
    ReturnType, Safety, Stmt, Type, Visibility, parse_str,
};

use self::validate::validate_method_collisions;
use crate::attr::{
    DefaultFallback, DeriveTarget, FieldOptions, StructOptions, combine_error, deprecated_attrs,
    doc_paragraph, named_fields, raw_stem,
};
use crate::case::{to_pascal_case, to_snake_case};
use crate::defaults::MacroDefaults;
use crate::setter::{SetterStrategy, resolve_setter_strategy};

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

/// Receiver captured by an inherent method builder.
pub(crate) enum ReceiverSpec {
    Ref { lifetime: Lifetime, self_ty: Type },
    RefMut { lifetime: Lifetime, self_ty: Type },
    Owned { self_ty: Type },
}

impl ReceiverSpec {
    pub(crate) fn storage_tokens(&self) -> TokenStream {
        match self {
            Self::Ref { lifetime, self_ty } => quote! { &#lifetime #self_ty },
            Self::RefMut { lifetime, self_ty } => quote! { &#lifetime mut #self_ty },
            Self::Owned { self_ty } => quote! { #self_ty },
        }
    }

    pub(crate) fn start_param(&self) -> TokenStream {
        match self {
            Self::Ref {
                lifetime,
                self_ty: _,
            } => quote! { &#lifetime self },
            Self::RefMut {
                lifetime,
                self_ty: _,
            } => quote! { &#lifetime mut self },
            Self::Owned { self_ty: _ } => quote! { self },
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
    pub(crate) param_muts: Vec<bool>,
    pub(crate) fn_docs: Vec<Attribute>,
}

/// Metadata for an inherent `impl` method builder target.
pub(crate) struct ImplMethodTarget {
    pub(crate) self_ty: Type,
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

/// Plan for one field or param on a builder.
pub(crate) struct BuilderFieldSpec {
    pub(crate) ident: Ident,
    pub(crate) storage_ident: Ident,
    pub(crate) stem: String,
    pub(crate) slot_ident: Ident,
    pub(crate) setter_state_ident: Ident,
    pub(crate) ty: Type,
    pub(crate) vis: Visibility,
    pub(crate) doc_lines: Vec<String>,
    pub(crate) deprecated_attrs: Vec<Attribute>,
    pub(crate) overwritable: bool,
    pub(crate) setter: SetterStrategy,
    pub(crate) requirement: FieldRequirement,
}

impl BuilderFieldSpec {
    pub(crate) fn is_required(&self) -> bool {
        matches!(self.requirement, FieldRequirement::Required)
    }

    pub(crate) fn is_skipped(&self) -> bool {
        matches!(self.setter, SetterStrategy::Skip)
    }
}

/// Private mutable builder-local field declared with `#[bok(field)]`.
pub(crate) struct DirectFieldSpec {
    pub(crate) ident: Ident,
    pub(crate) ty: Type,
    pub(crate) init: DefaultFallback,
}

/// Tracks generated slot and storage identifiers so distinct fields never
/// collide.
#[derive(Default)]
pub(crate) struct BuilderNameTracker {
    slots: BTreeSet<String>,
    storage: BTreeSet<String>,
}

/// Full plan for one builder.
pub(crate) struct BuilderSpec {
    pub(crate) target: BuilderTarget,
    pub(crate) builder_name: Ident,
    pub(crate) state_mod: Ident,
    pub(crate) start_fn: Ident,
    pub(crate) finish_fn: Ident,
    pub(crate) prefix: String,
    pub(crate) vis: Visibility,
    pub(crate) cfg_attrs: Vec<Attribute>,
    pub(crate) deprecated_attrs: Vec<Attribute>,
    pub(crate) generics: Generics,
    pub(crate) crate_path: Path,
    pub(crate) direct_fields: Vec<DirectFieldSpec>,
    pub(crate) fields: Vec<BuilderFieldSpec>,
}

impl BuilderSpec {
    pub(crate) fn from_derive(parsed: &DeriveInput) -> Result<Self> {
        let struct_opts = StructOptions::parse(&parsed.attrs, DeriveTarget::Builder)?;
        let raw_fields = named_fields(parsed, "Builder")?;
        let naming = &MacroDefaults::get().naming;
        let span = parsed.ident.span();

        let vis = struct_opts
            .vis
            .clone()
            .unwrap_or_else(|| parsed.vis.clone());
        let builder_name = struct_opts.builder_name.clone().unwrap_or_else(|| {
            format_ident!("{}{}", parsed.ident, naming.builder_suffix, span = span)
        });
        let state_mod = struct_opts.state_mod.clone().unwrap_or_else(|| {
            let snake = to_snake_case(&raw_stem(&parsed.ident));
            format_ident!("{snake}{}", naming.state_mod_suffix, span = span)
        });
        let start_fn = struct_opts
            .start_fn
            .clone()
            .unwrap_or_else(|| Ident::new(&naming.start_fn, span));
        let finish_fn = struct_opts
            .finish_fn
            .clone()
            .unwrap_or_else(|| Ident::new(&naming.finish_fn, span));
        let to_builder_fn = (!struct_opts.no_to_builder).then(|| {
            struct_opts
                .to_builder_fn
                .clone()
                .unwrap_or_else(|| Ident::new(&naming.to_builder_fn, span))
        });
        let prefix = struct_opts
            .prefix
            .resolve(&naming.builder_prefix)
            .to_owned();
        let crate_path = resolve_crate_path(struct_opts.crate_path.clone(), span)?;
        let (direct_fields, fields) = collect_struct_fields(&raw_fields, &struct_opts, &vis)?;

        let spec = Self {
            target: BuilderTarget::Struct(StructTarget {
                target_name: parsed.ident.clone(),
                to_builder_fn,
            }),
            builder_name,
            state_mod,
            start_fn,
            finish_fn,
            prefix,
            vis,
            cfg_attrs: Vec::new(),
            deprecated_attrs: deprecated_attrs(&parsed.attrs),
            generics: parsed.generics.clone(),
            crate_path,
            direct_fields,
            fields,
        };
        spec.validate_method_collisions()?;
        Ok(spec)
    }

    pub(crate) fn validate_method_collisions(&self) -> Result<()> {
        validate_method_collisions(self)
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
}

fn collect_struct_fields(
    raw_fields: &[&Field],
    struct_opts: &StructOptions,
    vis: &Visibility,
) -> Result<(Vec<DirectFieldSpec>, Vec<BuilderFieldSpec>)> {
    let storage_prefix = &MacroDefaults::get().naming.field_storage_prefix;
    let mut names = BuilderNameTracker::default();
    let mut parsed_fields = Vec::with_capacity(raw_fields.len());
    let mut errors: Option<Error> = None;

    for &field in raw_fields {
        let Some(ident) = field.ident.as_ref() else {
            combine_error(
                &mut errors,
                Error::new(field.span(), "expected a named struct field"),
            );
            continue;
        };
        match FieldOptions::parse(&field.attrs, DeriveTarget::Builder) {
            Ok(field_opts) => {
                if field_opts.builder_field.is_some()
                    && let Some(stripped) = raw_stem(ident).strip_prefix(storage_prefix)
                {
                    names.storage.insert(stripped.to_owned());
                }
                parsed_fields.push((field, ident, field_opts));
            }
            Err(err) => combine_error(&mut errors, err),
        }
    }
    if let Some(err) = errors {
        return Err(err);
    }

    let mut direct_fields = Vec::new();
    let mut fields = Vec::new();
    for (field, ident, field_opts) in parsed_fields {
        if let Some((init, _)) = &field_opts.builder_field {
            let raw_name = raw_stem(ident);
            if MacroDefaults::get().is_reserved_builder_field(&raw_name) {
                combine_error(
                    &mut errors,
                    Error::new(
                        ident.span(),
                        format!("field name `{raw_name}` is reserved by `bok` builders"),
                    ),
                );
                continue;
            }
            direct_fields.push(DirectFieldSpec {
                ident: ident.clone(),
                ty: field.ty.clone(),
                init: init.clone(),
            });
        } else {
            match build_param_spec(
                ident.clone(),
                field.ty.clone(),
                &field.attrs,
                struct_opts,
                &field_opts,
                vis,
                &mut names,
            ) {
                Ok(spec) => fields.push(spec),
                Err(err) => combine_error(&mut errors, err),
            }
        }
    }
    if let Some(err) = errors {
        return Err(err);
    }
    Ok((direct_fields, fields))
}

pub(crate) fn resolve_crate_path(override_path: Option<Path>, span: Span) -> Result<Path> {
    override_path.map_or_else(
        || {
            parse_str(&MacroDefaults::get().naming.crate_path).map_err(|err| {
                Error::new(
                    span,
                    format!("invalid default crate path in defaults.toml: {err}"),
                )
            })
        },
        Ok,
    )
}

pub(crate) fn build_param_spec(
    ident: Ident,
    ty: Type,
    attrs: &[Attribute],
    struct_opts: &StructOptions,
    field_opts: &FieldOptions,
    default_vis: &Visibility,
    names: &mut BuilderNameTracker,
) -> Result<BuilderFieldSpec> {
    if let Some((_, span)) = &field_opts.builder_field {
        return Err(Error::new(
            *span,
            "`#[bok(field)]` is only supported on `#[derive(Builder)]` structs",
        ));
    }
    let raw_name = raw_stem(&ident);
    if MacroDefaults::get().is_reserved_builder_field(&raw_name) {
        return Err(Error::new(
            ident.span(),
            format!("field name `{raw_name}` is reserved by `bok` builders"),
        ));
    }
    let stem = field_opts
        .rename
        .as_ref()
        .map_or_else(|| raw_name.clone(), |(name, _)| name.clone());
    let slot_name = unique_slot_name(&raw_name, &mut names.slots, ident.span())?;
    let slot_ident = Ident::new(&slot_name, ident.span());
    let storage_ident = unique_storage_ident(&raw_name, &mut names.storage, ident.span());
    let setter_state_ident = format_ident!("Set{slot_name}", span = ident.span());
    let vis = field_opts
        .vis
        .as_ref()
        .map_or_else(|| default_vis.clone(), |(vis, _)| vis.clone());
    let overwritable = struct_opts.overwritable || field_opts.overwritable.is_some();
    let setter = resolve_setter_strategy(&ty, struct_opts, field_opts)?;
    let requirement = resolve_requirement(&setter, field_opts.default.as_ref());

    Ok(BuilderFieldSpec {
        ident,
        storage_ident,
        stem,
        slot_ident,
        setter_state_ident,
        ty,
        vis,
        doc_lines: doc_paragraph(attrs),
        deprecated_attrs: deprecated_attrs(attrs),
        overwritable,
        setter,
        requirement,
    })
}

pub(crate) fn unique_slot_name(
    raw_field: &str,
    seen: &mut BTreeSet<String>,
    span: Span,
) -> Result<String> {
    let base = to_pascal_case(raw_field);
    let candidate = if base.is_empty() || base.chars().next().is_some_and(|ch| ch.is_ascii_digit())
    {
        format!("Field{base}")
    } else {
        base
    };
    if !seen.insert(candidate.clone()) {
        return Err(Error::new(
            span,
            format!("builder state slot `{candidate}` collides with another field"),
        ));
    }
    Ok(candidate)
}

pub(crate) fn unique_storage_ident(
    raw_field: &str,
    seen: &mut BTreeSet<String>,
    span: Span,
) -> Ident {
    let prefix = &MacroDefaults::get().naming.field_storage_prefix;
    let snake = to_snake_case(raw_field);
    let base = if snake.is_empty() { String::from("field") } else { snake };
    if seen.insert(base.clone()) {
        return format_ident!("{prefix}{base}", span = span);
    }
    let mut suffix = 2_usize;
    loop {
        let candidate = format!("{base}_{suffix}");
        if seen.insert(candidate.clone()) {
            return format_ident!("{prefix}{candidate}", span = span);
        }
        suffix += 1;
    }
}

pub(crate) fn resolve_requirement(
    setter: &SetterStrategy,
    default_opt: Option<&(DefaultFallback, Span)>,
) -> FieldRequirement {
    match default_opt {
        Some((DefaultFallback::TraitDefault, _)) => return FieldRequirement::TraitDefault,
        Some((DefaultFallback::Expr(expr), _)) => {
            return FieldRequirement::DefaultExpr(expr.clone());
        }
        None => {}
    }
    match setter {
        SetterStrategy::Skip => FieldRequirement::TraitDefault,
        SetterStrategy::Flag => FieldRequirement::BoolFalse,
        SetterStrategy::Optional {
            inner: _,
            conversion: _,
        }
        | SetterStrategy::NestedOption(_) => FieldRequirement::OptionNone,
        SetterStrategy::Nested(_)
        | SetterStrategy::Iter { mode: _, shape: _ }
        | SetterStrategy::CustomWith(_)
        | SetterStrategy::Direct {
            ty: _,
            conversion: _,
        } => FieldRequirement::Required,
    }
}
