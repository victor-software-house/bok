//! Validation checks for method collisions and `const` builders.

use std::collections::BTreeMap;

use proc_macro2::Span;
use syn::{Error, Result, Type};

use super::{BuilderFieldSpec, BuilderSpec, BuilderTarget, FieldRequirement};
use crate::attr::{prefixed_ident, raw_stem};
use crate::classify::is_known_heap_owned;
use crate::defaults::naming;
use crate::error::{MacroError, combine_error};
use crate::setter::{Conversion, SetterStrategy};

/// Checks `#[bok(const)]` restrictions on fields and setters.
pub(super) fn validate_const_builder(spec: &BuilderSpec) -> Result<()> {
    let mut errors: Option<Error> = None;
    for field in &spec.start_fn_fields {
        if matches!(field.conversion, Conversion::Into) {
            combine_error(
                &mut errors,
                MacroError::InvalidUsage {
                    message: String::from(
                        "`#[bok(const)]` does not support `into` on `start_fn` fields",
                    ),
                    help: None,
                    span: field.ident.span(),
                }
                .into(),
            );
        }
        check_const_field_ty(&field.ty, field.ident.span(), &mut errors);
    }
    for field in &spec.fields {
        validate_const_field(field, &mut errors);
    }
    if let Some(err) = errors {
        return Err(err);
    }
    Ok(())
}

fn check_const_field_ty(ty: &Type, span: Span, errors: &mut Option<Error>) {
    if is_known_heap_owned(ty) {
        combine_error(
            errors,
            MacroError::InvalidUsage {
                message: String::from(
                    "`#[bok(const)]` does not support heap-owning fields with destructors",
                ),
                help: None,
                span,
            }
            .into(),
        );
    }
}

fn validate_const_field(field: &BuilderFieldSpec, errors: &mut Option<Error>) {
    let span = field.ident.span();
    check_const_field_ty(&field.ty, span, errors);
    if matches!(field.requirement, FieldRequirement::TraitDefault) {
        combine_error(
            errors,
            MacroError::InvalidUsage {
                message: String::from(
                    "`#[bok(const)]` requires an explicit `#[bok(default = <const expr>)]` instead of bare `#[bok(default)]`",
                ),
                help: None,
                span,
            }
            .into(),
        );
    }
    if !field.accumulators.is_empty() {
        combine_error(
            errors,
            MacroError::InvalidUsage {
                message: String::from(
                    "`#[bok(const)]` does not support collection accumulators (`each`)",
                ),
                help: None,
                span,
            }
            .into(),
        );
    }
    let unsupported = match &field.setter {
        SetterStrategy::Skip
        | SetterStrategy::Flag
        | SetterStrategy::Direct {
            ty: _,
            conversion: Conversion::Exact,
        }
        | SetterStrategy::Optional {
            inner: _,
            conversion: Conversion::Exact,
        } => None,
        SetterStrategy::Direct {
            ty: _,
            conversion: Conversion::Into,
        }
        | SetterStrategy::Optional {
            inner: _,
            conversion: Conversion::Into,
        } => Some("`into`"),
        SetterStrategy::Nested(_) | SetterStrategy::NestedOption(_) => Some("`nested`"),
        SetterStrategy::Iter { into: _, shape: _ } => Some("`iter`"),
        SetterStrategy::Conv { conv: _, ty: _ }
        | SetterStrategy::ConvOption { conv: _, inner: _ } => {
            Some("`try_into`/`from_str`/`clone`/`map`")
        }
    };
    if let Some(label) = unsupported {
        combine_error(
            errors,
            MacroError::InvalidUsage {
                message: format!("`#[bok(const)]` does not support {label} setters"),
                help: None,
                span,
            }
            .into(),
        );
    }
}

/// Fails when two generated methods share a name.
pub(super) fn validate_method_collisions(spec: &BuilderSpec) -> Result<()> {
    let mut builder_methods: BTreeMap<String, String> = BTreeMap::new();
    let mut errors: Option<Error> = None;
    builder_methods.insert(raw_stem(&spec.finish_fn), String::from("finish method"));

    if let BuilderTarget::Struct(target) = &spec.target
        && let Some(to_builder) = &target.to_builder_fn
        && raw_stem(&spec.start_fn) == raw_stem(to_builder)
    {
        combine_error(
            &mut errors,
            MacroError::InvalidUsage {
                message: format!(
                    "generated builder entrypoint `{}` collides with `{}`",
                    spec.start_fn, to_builder
                ),
                help: None,
                span: to_builder.span(),
            }
            .into(),
        );
    }

    for field in &spec.start_fn_fields {
        if let Some(getter) = &field.getter {
            let prefix = spec.effective_getter_prefix(getter);
            let name = getter
                .name
                .clone()
                .unwrap_or_else(|| format!("{prefix}{}", field.stem));
            register_method(
                &mut builder_methods,
                name,
                format!("getter for `{}`", field.ident),
                field.ident.span(),
                &mut errors,
            );
        }
    }
    for field in &spec.direct_fields {
        if let Some(getter) = &field.getter {
            let prefix = spec.effective_getter_prefix(getter);
            let name = getter
                .name
                .clone()
                .unwrap_or_else(|| format!("{prefix}{}", raw_stem(&field.ident)));
            register_method(
                &mut builder_methods,
                name,
                format!("getter for `{}`", field.ident),
                field.ident.span(),
                &mut errors,
            );
        }
    }

    for field in &spec.fields {
        if !field.is_skipped() {
            register_field_methods(spec, field, &mut builder_methods, &mut errors);
        }
    }

    if let Some(err) = errors {
        return Err(err);
    }
    Ok(())
}

fn register_field_methods(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
    builder_methods: &mut BTreeMap<String, String>,
    errors: &mut Option<Error>,
) {
    let prefix = field.effective_prefix(&spec.setter_prefix);
    let primary = match prefixed_ident(prefix, &field.stem, field.ident.span()) {
        Ok(id) => id,
        Err(err) => {
            combine_error(errors, err);
            return;
        }
    };
    let primary_name = raw_stem(&primary);
    let span = field.ident.span();
    register_method(
        builder_methods,
        primary_name,
        format!("setter for `{}`", field.ident),
        span,
        errors,
    );
    match &field.setter {
        SetterStrategy::Flag | SetterStrategy::NestedOption(_) => {
            register_method(
                builder_methods,
                format!("{}{}", naming::CLEAR_PREFIX, field.stem),
                format!("clear setter for `{}`", field.ident),
                span,
                errors,
            );
        }
        SetterStrategy::Optional {
            inner: _,
            conversion: _,
        }
        | SetterStrategy::ConvOption { conv: _, inner: _ } => {
            register_method(
                builder_methods,
                format!("{}{}", naming::CLEAR_PREFIX, field.stem),
                format!("clear setter for `{}`", field.ident),
                span,
                errors,
            );
            register_method(
                builder_methods,
                format!("{}{}", naming::MAYBE_PREFIX, field.stem),
                format!("maybe setter for `{}`", field.ident),
                span,
                errors,
            );
        }
        SetterStrategy::Skip
        | SetterStrategy::Nested(_)
        | SetterStrategy::Iter { into: _, shape: _ }
        | SetterStrategy::Conv { conv: _, ty: _ }
        | SetterStrategy::Direct {
            ty: _,
            conversion: _,
        } => {}
    }
    for accum in &field.accumulators {
        register_method(
            builder_methods,
            accum.method.clone(),
            format!("accumulator for `{}`", field.ident),
            accum.span,
            errors,
        );
    }
    if let Some(getter) = &field.getter {
        let getter_prefix = spec.effective_getter_prefix(getter);
        let name = getter
            .name
            .clone()
            .unwrap_or_else(|| format!("{getter_prefix}{}", field.stem));
        register_method(
            builder_methods,
            name,
            format!("getter for `{}`", field.ident),
            span,
            errors,
        );
    }
}

fn register_method(
    seen: &mut BTreeMap<String, String>,
    name: String,
    label: String,
    span: Span,
    errors: &mut Option<Error>,
) {
    if let Some(existing) = seen.get(&name) {
        combine_error(
            errors,
            MacroError::InvalidUsage {
                message: format!(
                    "generated builder method `{name}` ({label}) collides with {existing}"
                ),
                help: None,
                span,
            }
            .into(),
        );
    } else {
        seen.insert(name, label);
    }
}
