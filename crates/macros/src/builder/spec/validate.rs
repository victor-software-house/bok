//! Validation checks for method collisions, `const` builders, and
//! `default_impl`.

use std::collections::BTreeMap;

use proc_macro2::Span;
use syn::{Error, Result};

use super::{BuilderFieldSpec, BuilderSpec, BuilderTarget, FieldRequirement};
use crate::attr::{BoolSetterPolicy, combine_error, prefixed_ident, raw_stem};
use crate::classify::is_known_heap_owned;
use crate::defaults::{MacroDefaults, NamingDefaults};
use crate::setter::{Conversion, SetterStrategy};

/// Checks `#[bok(const)]` restrictions on fields and setters.
pub(super) fn validate_const_builder(spec: &BuilderSpec) -> Result<()> {
    let mut errors: Option<Error> = None;
    for field in &spec.start_fn_fields {
        if matches!(field.conversion, Conversion::Into) {
            combine_error(
                &mut errors,
                Error::new(
                    field.ident.span(),
                    "`#[bok(const)]` does not support `into` on `start_fn` fields",
                ),
            );
        }
        if is_known_heap_owned(&field.ty) {
            combine_error(
                &mut errors,
                Error::new(
                    field.ident.span(),
                    "`#[bok(const)]` does not support heap-owning fields with destructors",
                ),
            );
        }
    }
    for field in &spec.fields {
        if is_known_heap_owned(&field.ty) {
            combine_error(
                &mut errors,
                Error::new(
                    field.ident.span(),
                    "`#[bok(const)]` does not support heap-owning fields with destructors",
                ),
            );
        }
        if matches!(field.requirement, FieldRequirement::TraitDefault) {
            combine_error(
                &mut errors,
                Error::new(
                    field.ident.span(),
                    "`#[bok(const)]` requires an explicit `#[bok(default = <const expr>)]` instead of bare `#[bok(default)]`",
                ),
            );
        }
        if !field.accumulators.is_empty() {
            combine_error(
                &mut errors,
                Error::new(
                    field.ident.span(),
                    "`#[bok(const)]` does not support collection accumulators (`push`/`insert`)",
                ),
            );
        }
        let unsupported = match &field.setter {
            SetterStrategy::Skip
            | SetterStrategy::Flag { bool_setter: _ }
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
            SetterStrategy::Iter { mode: _, shape: _ } => Some("`iter`/`iter_into`"),
            SetterStrategy::CustomWith { target: _, ty: _ }
            | SetterStrategy::CustomWithOption {
                target: _,
                inner: _,
            } => Some("`with = ...`"),
        };
        if let Some(label) = unsupported {
            combine_error(
                &mut errors,
                Error::new(
                    field.ident.span(),
                    format!("`#[bok(const)]` does not support {label} setters"),
                ),
            );
        }
    }
    if let Some(err) = errors {
        return Err(err);
    }
    Ok(())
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
            Error::new(
                to_builder.span(),
                format!(
                    "generated builder entrypoint `{}` collides with `{}`",
                    spec.start_fn, to_builder
                ),
            ),
        );
    }

    let naming = &MacroDefaults::get().naming;
    let getter_prefix = &naming.builder_getter_prefix;
    for field in &spec.start_fn_fields {
        if let Some(getter) = &field.getter {
            let name = getter
                .name
                .clone()
                .unwrap_or_else(|| format!("{getter_prefix}{}", field.stem));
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
            let name = getter
                .name
                .clone()
                .unwrap_or_else(|| format!("{getter_prefix}{}", raw_stem(&field.ident)));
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
            register_field_methods(spec, field, naming, &mut builder_methods, &mut errors);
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
    naming: &NamingDefaults,
    builder_methods: &mut BTreeMap<String, String>,
    errors: &mut Option<Error>,
) {
    let primary = match prefixed_ident(&spec.prefix, &field.stem, field.ident.span()) {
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
        primary_name.clone(),
        format!("setter for `{}`", field.ident),
        span,
        errors,
    );
    match &field.setter {
        SetterStrategy::Flag { bool_setter } => {
            register_method(
                builder_methods,
                format!("{}{}", naming.clear_prefix, field.stem),
                format!("clear setter for `{}`", field.ident),
                span,
                errors,
            );
            let set_name = format!("{}{}", naming.bool_setter_prefix, field.stem);
            if *bool_setter == BoolSetterPolicy::Emit && set_name != primary_name {
                register_method(
                    builder_methods,
                    set_name,
                    format!("bool setter for `{}`", field.ident),
                    span,
                    errors,
                );
            }
        }
        SetterStrategy::NestedOption(_) => {
            register_method(
                builder_methods,
                format!("{}{}", naming.clear_prefix, field.stem),
                format!("clear setter for `{}`", field.ident),
                span,
                errors,
            );
        }
        SetterStrategy::Optional {
            inner: _,
            conversion: _,
        }
        | SetterStrategy::CustomWithOption {
            target: _,
            inner: _,
        } => {
            register_method(
                builder_methods,
                format!("{}{}", naming.clear_prefix, field.stem),
                format!("clear setter for `{}`", field.ident),
                span,
                errors,
            );
            register_method(
                builder_methods,
                format!("{}{}", naming.maybe_prefix, field.stem),
                format!("maybe setter for `{}`", field.ident),
                span,
                errors,
            );
        }
        SetterStrategy::Skip
        | SetterStrategy::Nested(_)
        | SetterStrategy::Iter { mode: _, shape: _ }
        | SetterStrategy::CustomWith { target: _, ty: _ }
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
        let name = getter
            .name
            .clone()
            .unwrap_or_else(|| format!("{}{}", naming.builder_getter_prefix, field.stem));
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
            Error::new(
                span,
                format!("generated builder method `{name}` ({label}) collides with {existing}"),
            ),
        );
    } else {
        seen.insert(name, label);
    }
}
