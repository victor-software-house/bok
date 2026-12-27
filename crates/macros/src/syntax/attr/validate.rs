//! Checks inactive scopes and field option clashes.

use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::{Error, Result, Token};

#[cfg(feature = "builder")]
use super::FieldOptions;
use super::{skip_meta, unknown_option};
use crate::defaults::MacroDefaults;

/// Checks one option in a scope that is off for this derive.
pub(super) fn validate_inactive_struct_option(meta: &ParseNestedMeta<'_>) -> Result<()> {
    let Some(ident) = meta.path.get_ident() else {
        return Err(unknown_option(
            meta,
            "struct",
            &MacroDefaults::get().options.struct_opts,
        ));
    };
    let key = ident.to_string();
    if matches!(key.as_str(), "with" | "getters" | "builder" | "defaults") {
        return Err(Error::new(
            meta.path.span(),
            format!("nested `#[bok({key}(...))]` scope is not allowed inside another derive scope"),
        ));
    }
    if !MacroDefaults::get().is_known_struct_opt(&key) {
        return Err(unknown_option(
            meta,
            "struct",
            &MacroDefaults::get().options.struct_opts,
        ));
    }
    skip_meta(meta)
}

/// Checks one option in an inactive field scope.
pub(super) fn validate_inactive_field_option(meta: &ParseNestedMeta<'_>) -> Result<()> {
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

/// Checks builder option clashes on one field.
#[cfg(feature = "builder")]
pub(super) fn validate_builder_field_conflicts(opts: &FieldOptions) -> Result<()> {
    if let Some((_, field_span)) = &opts.builder_field {
        let conflict = [
            (opts.skip.is_some(), "skip"),
            (opts.default.is_some(), "default"),
            (opts.overwritable.is_some(), "overwritable"),
            (opts.start_fn.is_some(), "start_fn"),
            (opts.required.is_some(), "required"),
            (opts.into.is_some(), "into`/`exact"),
            (opts.bool_policy.is_some(), "flag`/`bool_param"),
            (opts.mode.is_some(), "nested`/`iter`/`with"),
            (!opts.accumulators.is_empty(), "push`/`insert"),
            (opts.rename.is_some(), "rename"),
            (opts.vis.is_some(), "vis"),
        ]
        .into_iter()
        .find_map(|(present, label)| present.then_some(label));
        if let Some(label) = conflict {
            return Err(Error::new(
                *field_span,
                format!("`#[bok(field)]` cannot be combined with `{label}`"),
            ));
        }
    }
    if let Some(start_span) = opts.start_fn {
        let conflict = [
            (opts.skip.is_some(), "skip"),
            (opts.default.is_some(), "default"),
            (opts.overwritable.is_some(), "overwritable"),
            (opts.bool_policy.is_some(), "flag`/`bool_param"),
            (opts.mode.is_some(), "nested`/`iter`/`with"),
            (!opts.accumulators.is_empty(), "push`/`insert"),
        ]
        .into_iter()
        .find_map(|(present, label)| present.then_some(label));
        if let Some(label) = conflict {
            return Err(Error::new(
                start_span,
                format!("`#[bok(start_fn)]` cannot be combined with `{label}`"),
            ));
        }
    }
    if let (Some(req_span), Some(_)) = (opts.required, &opts.default) {
        return Err(Error::new(
            req_span,
            "`#[bok(required)]` cannot be combined with `#[bok(default)]`",
        ));
    }
    if let (Some(req_span), Some(_)) = (opts.required, opts.skip) {
        return Err(Error::new(
            req_span,
            "`#[bok(required)]` cannot be combined with `#[bok(skip)]`",
        ));
    }
    Ok(())
}
