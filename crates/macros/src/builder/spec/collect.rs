//! Field collection and slot naming helpers for `BuilderSpec`.

use std::collections::BTreeSet;

use proc_macro2::Span;
use quote::format_ident;
use syn::{Attribute, Error, Ident, Pat, Result, Type, Visibility};

use super::{
    BuilderFieldSpec, BuilderNameTracker, DirectFieldSpec, FieldRequirement, StartFnFieldSpec,
    resolve_builder_getter,
};
use crate::{
    attr::{
        DefaultFallback, DeriveTarget, FieldInclusion, FieldOptions, FieldReqPolicy, NamedField,
        ParamMut, PrefixPolicy, SelectedField, StructOptions, cfg_attrs, deprecated_attrs,
        doc_paragraph, raw_stem,
    },
    case::{to_pascal_case, to_snake_case},
    defaults::{is_reserved_builder_field, naming},
    error::{MacroError, combine_error},
    setter::{
        ResolvedPolicy, SetterStrategy, resolve_conversion, resolve_field_policy,
        resolve_setter_strategy,
    },
};

pub(super) type CollectedFields = (
    Vec<StartFnFieldSpec>,
    Vec<DirectFieldSpec>,
    Vec<BuilderFieldSpec>,
);

pub(super) fn collect_struct_fields(
    raw_fields: &[NamedField<'_>],
    struct_opts: &StructOptions,
    vis: &Visibility,
) -> Result<CollectedFields> {
    let selected = struct_opts.selection.select_fields(
        raw_fields,
        "builder",
        |field| FieldOptions::parse(&field.attrs, DeriveTarget::Builder),
        FieldOptions::mark_state,
    )?;

    let mut names = BuilderNameTracker::default();
    let storage_prefix = naming::FIELD_STORAGE_PREFIX;
    for entry in &selected {
        if entry.inclusion.is_included()
            && entry.opts.builder_field.is_set()
            && let Some(stripped) = raw_stem(entry.ident).strip_prefix(storage_prefix)
        {
            names.storage.insert(stripped.to_owned());
        }
    }

    let mut collected: CollectedFields =
        (Vec::new(), Vec::new(), Vec::with_capacity(selected.len()));
    let mut errors: Option<Error> = None;

    for (index, entry) in selected.into_iter().enumerate() {
        if let Err(err) =
            collect_one_struct_field(index, entry, struct_opts, vis, &mut names, &mut collected)
        {
            combine_error(&mut errors, err);
        }
    }
    if let Some(err) = errors {
        return Err(err);
    }
    Ok(collected)
}

fn collect_one_struct_field(
    index: usize,
    selected: SelectedField<'_, FieldOptions>,
    struct_opts: &StructOptions,
    vis: &Visibility,
    names: &mut BuilderNameTracker,
    (start_fn_fields, direct_fields, fields): &mut CollectedFields,
) -> Result<()> {
    let SelectedField {
        field,
        ident,
        opts: field_opts,
        inclusion,
    } = selected;
    let raw_name = raw_stem(ident);
    if is_reserved_builder_field(&raw_name) {
        return Err(MacroError::InvalidUsage {
            message: format!("field name `{raw_name}` is reserved by `bok` builders"),
            help: None,
            span: ident.span(),
        }
        .into());
    }
    match inclusion {
        FieldInclusion::Excluded => check_excluded_builder_conflicts(&field_opts)?,
        FieldInclusion::Included => {
            if let Some(init) = field_opts.builder_field.get() {
                let field_vis = field_opts.vis.get().unwrap_or(vis).clone();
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
                return Ok(());
            }
            if field_opts.start_fn.is_set() {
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
                    names,
                ));
                return Ok(());
            }
        }
    }
    fields.push(build_field_spec(
        ident,
        None,
        index,
        ParamMut::Immutable,
        &field.ty,
        &field.attrs,
        struct_opts,
        &field_opts,
        inclusion,
        vis,
        names,
    )?);
    Ok(())
}

fn check_excluded_builder_conflicts(opts: &FieldOptions) -> Result<()> {
    let conflict = [
        (opts.builder_field.span(), "field"),
        (opts.start_fn.span(), "start_fn"),
        (opts.required.span(), "required"),
    ]
    .into_iter()
    .find_map(|(span, label)| span.map(|s| (s, label)));

    if let Some((span, left)) = conflict {
        return Err(MacroError::Conflict {
            left,
            right: "only/except",
            span,
        }
        .into());
    }
    Ok(())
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
        .get()
        .cloned()
        .unwrap_or_else(|| raw_name.clone());
    let vis = field_opts.vis.get().unwrap_or(default_vis).clone();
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
    inclusion: FieldInclusion,
    default_vis: &Visibility,
    names: &mut BuilderNameTracker,
) -> Result<BuilderFieldSpec> {
    let policy = resolve_field_policy(ty, struct_opts, field_opts);
    let setter = match inclusion {
        FieldInclusion::Excluded => SetterStrategy::Skip,
        FieldInclusion::Included => resolve_setter_strategy(ty, struct_opts, field_opts)?,
    };
    let requirement = resolve_requirement(&setter, field_opts, &policy);
    let raw_name = raw_stem(ident);
    let stem = field_opts
        .rename
        .get()
        .cloned()
        .unwrap_or_else(|| raw_name.clone());
    let prefix = field_opts
        .prefix
        .get()
        .cloned()
        .unwrap_or(PrefixPolicy::Default);
    let vis = field_opts.vis.get().unwrap_or(default_vis).clone();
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
        prefix,
        slot_ident,
        setter_state_ident,
        ty: ty.clone(),
        vis,
        doc_lines: doc_paragraph(attrs),
        cfg_attrs: cfg_attrs(attrs),
        deprecated_attrs: deprecated_attrs(attrs),
        overwrite: policy.overwrite,
        into_policy: policy.into,
        setter,
        requirement,
        accumulators: field_opts.accumulators.clone(),
        getter: resolve_builder_getter(struct_opts, field_opts),
    })
}

fn resolve_requirement(
    setter: &SetterStrategy,
    field_opts: &FieldOptions,
    policy: &ResolvedPolicy,
) -> FieldRequirement {
    field_opts.default.get().map_or_else(
        || {
            if matches!(setter, SetterStrategy::Skip) {
                FieldRequirement::TraitDefault
            } else if field_opts.required.is_set() || policy.required == FieldReqPolicy::Required {
                FieldRequirement::Required
            } else {
                match setter {
                    SetterStrategy::Flag => FieldRequirement::BoolFalse,
                    SetterStrategy::Optional {
                        inner: _,
                        conversion: _,
                    }
                    | SetterStrategy::NestedOption(_)
                    | SetterStrategy::ConvOption { conv: _, inner: _ } => {
                        FieldRequirement::OptionNone
                    }
                    SetterStrategy::Skip => FieldRequirement::TraitDefault,
                    SetterStrategy::Direct {
                        ty: _,
                        conversion: _,
                    }
                    | SetterStrategy::Nested(_)
                    | SetterStrategy::Iter { into: _, shape: _ }
                    | SetterStrategy::Conv { conv: _, ty: _ } => {
                        if policy.default_from_on {
                            FieldRequirement::TraitDefault
                        } else {
                            FieldRequirement::Required
                        }
                    }
                }
            }
        },
        |fallback| match fallback {
            DefaultFallback::TraitDefault => FieldRequirement::TraitDefault,
            DefaultFallback::Expr(expr) => FieldRequirement::DefaultExpr(expr.clone()),
        },
    )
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
        return Err(MacroError::InvalidUsage {
            message: format!("builder state slot `{candidate}` collides with another field"),
            help: None,
            span,
        }
        .into());
    }
    Ok(candidate)
}

pub(crate) fn unique_storage_ident(
    raw_field: &str,
    seen: &mut BTreeSet<String>,
    span: Span,
) -> Ident {
    let prefix = naming::FIELD_STORAGE_PREFIX;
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
