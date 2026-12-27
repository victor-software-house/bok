//! Field collection and slot naming helpers for `BuilderSpec`.

use std::collections::BTreeSet;

use proc_macro2::Span;
use quote::format_ident;
use syn::spanned::Spanned;
use syn::{Attribute, Error, Field, Ident, Pat, Result, Type, Visibility};

use super::{
    BuilderFieldSpec, BuilderNameTracker, DirectFieldSpec, FieldRequirement, StartFnFieldSpec,
    resolve_builder_getter,
};
use crate::attr::{
    DefaultFallback, DeriveTarget, FieldOptions, FieldReqPolicy, ParamMut, StructOptions,
    cfg_attrs, combine_error, deprecated_attrs, doc_paragraph, raw_stem,
};
use crate::case::{to_pascal_case, to_snake_case};
use crate::defaults::MacroDefaults;
use crate::setter::{
    SetterStrategy, resolve_conversion, resolve_field_policy, resolve_setter_strategy,
};

pub(super) type CollectedFields = (
    Vec<StartFnFieldSpec>,
    Vec<DirectFieldSpec>,
    Vec<BuilderFieldSpec>,
);

pub(super) fn collect_struct_fields(
    raw_fields: &[&Field],
    struct_opts: &StructOptions,
    vis: &Visibility,
) -> Result<CollectedFields> {
    let mut names = BuilderNameTracker::default();
    let storage_prefix = &MacroDefaults::get().naming.field_storage_prefix;
    for field in raw_fields {
        if let Some(ident) = field.ident.as_ref()
            && field.attrs.iter().any(|attr| attr.path().is_ident("bok"))
            && let Ok(opts) = FieldOptions::parse(&field.attrs, DeriveTarget::Builder)
            && opts.builder_field.is_some()
            && let Some(stripped) = raw_stem(ident).strip_prefix(storage_prefix.as_str())
        {
            names.storage.insert(stripped.to_owned());
        }
    }
    let mut start_fn_fields = Vec::new();
    let mut direct_fields = Vec::new();
    let mut fields = Vec::with_capacity(raw_fields.len());
    let mut errors: Option<Error> = None;

    for (index, field) in raw_fields.iter().enumerate() {
        let Some(ident) = field.ident.as_ref() else {
            combine_error(
                &mut errors,
                Error::new(field.span(), "expected a named struct field"),
            );
            continue;
        };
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
        let field_opts = match FieldOptions::parse(&field.attrs, DeriveTarget::Builder) {
            Ok(opts) => opts,
            Err(err) => {
                combine_error(&mut errors, err);
                continue;
            }
        };
        if let Some((ref init, _)) = field_opts.builder_field {
            let field_vis = field_opts
                .vis
                .as_ref()
                .map_or_else(|| vis.clone(), |(v, _)| v.clone());
            direct_fields.push(DirectFieldSpec {
                ident: ident.clone(),
                ty: field.ty.clone(),
                init: init.clone(),
                vis: field_vis,
                doc_lines: doc_paragraph(&field.attrs),
                cfg_attrs: cfg_attrs(&field.attrs),
                deprecated_attrs: deprecated_attrs(&field.attrs),
                getter: resolve_builder_getter(struct_opts, &field_opts),
            });
            continue;
        }
        if field_opts.start_fn.is_some() {
            start_fn_fields.push(build_start_fn_spec(
                ident,
                None,
                index,
                ParamMut::Immutable,
                &field.ty,
                &field.attrs,
                struct_opts,
                &field_opts,
                vis,
                &mut names,
            ));
            continue;
        }
        match build_field_spec(
            ident,
            None,
            index,
            ParamMut::Immutable,
            &field.ty,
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
    if let Some(err) = errors {
        return Err(err);
    }
    Ok((start_fn_fields, direct_fields, fields))
}

/// Builds a positional `#[bok(start_fn)]` field spec.
#[expect(
    clippy::too_many_arguments,
    reason = "shared positional field planner for struct derive and fn/impl builders"
)]
pub(crate) fn build_start_fn_spec(
    ident: &Ident,
    pat: Option<Pat>,
    param_index: usize,
    param_mut: ParamMut,
    ty: &Type,
    attrs: &[Attribute],
    struct_opts: &StructOptions,
    field_opts: &FieldOptions,
    default_vis: &Visibility,
    names: &mut BuilderNameTracker,
) -> StartFnFieldSpec {
    let policy = resolve_field_policy(ty, struct_opts, field_opts);
    let conversion = resolve_conversion(ty, policy.into);
    let raw_name = raw_stem(ident);
    let stem = field_opts
        .rename
        .as_ref()
        .map_or_else(|| raw_name.clone(), |(name, _)| name.clone());
    let vis = field_opts
        .vis
        .as_ref()
        .map_or_else(|| default_vis.clone(), |(v, _)| v.clone());
    let storage_ident = unique_storage_ident(&raw_name, &mut names.storage, ident.span());

    StartFnFieldSpec {
        ident: ident.clone(),
        pat,
        param_index,
        storage_ident,
        stem,
        ty: ty.clone(),
        conversion,
        vis,
        doc_lines: doc_paragraph(attrs),
        cfg_attrs: cfg_attrs(attrs),
        deprecated_attrs: deprecated_attrs(attrs),
        getter: resolve_builder_getter(struct_opts, field_opts),
        param_mut,
    }
}

/// Builds one [`BuilderFieldSpec`] shared between struct and function builders.
#[expect(
    clippy::too_many_arguments,
    reason = "shared field planner for struct derive and fn/impl builders"
)]
pub(crate) fn build_field_spec(
    ident: &Ident,
    pat: Option<Pat>,
    param_index: usize,
    param_mut: ParamMut,
    ty: &Type,
    attrs: &[Attribute],
    struct_opts: &StructOptions,
    field_opts: &FieldOptions,
    default_vis: &Visibility,
    names: &mut BuilderNameTracker,
) -> Result<BuilderFieldSpec> {
    let policy = resolve_field_policy(ty, struct_opts, field_opts);
    let setter = resolve_setter_strategy(ty, struct_opts, field_opts)?;
    let requirement = resolve_requirement(&setter, field_opts, policy.required);
    let raw_name = raw_stem(ident);
    let stem = field_opts
        .rename
        .as_ref()
        .map_or_else(|| raw_name.clone(), |(name, _)| name.clone());
    let vis = field_opts
        .vis
        .as_ref()
        .map_or_else(|| default_vis.clone(), |(v, _)| v.clone());
    let slot_name = unique_slot_name(&raw_name, &mut names.slots, ident.span())?;
    let slot_ident = Ident::new(&slot_name, ident.span());
    let setter_state_ident = format_ident!("Set{slot_ident}", span = ident.span());
    let storage_ident = unique_storage_ident(&raw_name, &mut names.storage, ident.span());

    Ok(BuilderFieldSpec {
        ident: ident.clone(),
        pat,
        param_index,
        param_mut,
        storage_ident,
        stem,
        slot_ident,
        setter_state_ident,
        ty: ty.clone(),
        vis,
        doc_lines: doc_paragraph(attrs),
        cfg_attrs: cfg_attrs(attrs),
        deprecated_attrs: deprecated_attrs(attrs),
        overwrite: policy.overwrite,
        setter,
        requirement,
        accumulators: field_opts.accumulators.clone(),
        getter: resolve_builder_getter(struct_opts, field_opts),
    })
}

fn resolve_requirement(
    setter: &SetterStrategy,
    field_opts: &FieldOptions,
    required: FieldReqPolicy,
) -> FieldRequirement {
    if let Some((fallback, _)) = &field_opts.default {
        return match fallback {
            DefaultFallback::TraitDefault => FieldRequirement::TraitDefault,
            DefaultFallback::Expr(expr) => FieldRequirement::DefaultExpr(expr.clone()),
        };
    }
    if matches!(setter, SetterStrategy::Skip) {
        return FieldRequirement::TraitDefault;
    }
    if required == FieldReqPolicy::Required {
        return FieldRequirement::Required;
    }
    match setter {
        SetterStrategy::Flag { bool_setter: _ } => FieldRequirement::BoolFalse,
        SetterStrategy::Optional {
            inner: _,
            conversion: _,
        }
        | SetterStrategy::NestedOption(_)
        | SetterStrategy::CustomWithOption {
            target: _,
            inner: _,
        } => FieldRequirement::OptionNone,
        SetterStrategy::Skip => FieldRequirement::TraitDefault,
        SetterStrategy::Direct {
            ty: _,
            conversion: _,
        }
        | SetterStrategy::Nested(_)
        | SetterStrategy::Iter { mode: _, shape: _ }
        | SetterStrategy::CustomWith { target: _, ty: _ } => FieldRequirement::Required,
    }
}

fn unique_slot_name(raw_field: &str, seen: &mut BTreeSet<String>, span: Span) -> Result<String> {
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
