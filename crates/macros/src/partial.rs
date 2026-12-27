//! Code generation for `#[derive(bok::Partial)]`.
//!
//! Emits a companion `Partial<Name>` overlay struct with optional fields,
//! `.is_empty()`, `.apply_to()`, `.merge()`, `.merged()`, and target helpers.

mod emit;
mod generics;
mod parse;
#[cfg(test)]
mod tests;

use proc_macro2::TokenStream;
use syn::{DeriveInput, Error, Result, parse2};

use self::emit::emit_partial;
use self::generics::check_used_generics;
use self::parse::{PartialFieldSlots, build_field_spec, parse_struct_options};
use crate::attr::{FieldInclusion, SelectedField, named_fields};
use crate::config::CrateConfig;
use crate::error::combine_error;

/// Expands `#[derive(bok::Partial)]` for a named-field struct.
pub(crate) fn expand(input: TokenStream) -> Result<TokenStream> {
    let parsed: DeriveInput = parse2(input)?;
    let config = CrateConfig::for_current_crate(parsed.ident.span())?;
    expand_with_config(&parsed, &config)
}

/// Expands `#[derive(bok::Partial)]` layered over `config`.
pub(crate) fn expand_with_config(
    parsed: &DeriveInput,
    config: &CrateConfig,
) -> Result<TokenStream> {
    let opts = parse_struct_options(parsed, config)?;
    let fields = named_fields(parsed, "Partial")?;
    let selected = opts.selection.select_fields(
        &fields,
        "partial",
        |field| PartialFieldSlots::parse(&field.attrs),
        PartialFieldSlots::mark_state,
    )?;

    let mut specs = Vec::with_capacity(selected.len());
    let mut errors: Option<Error> = None;
    for SelectedField {
        field,
        ident,
        opts: slots,
        inclusion,
    } in selected
    {
        let res = match inclusion {
            FieldInclusion::Included => {
                build_field_spec(field, ident.clone(), slots, &opts).map(Some)
            }
            FieldInclusion::Excluded => slots.check_excluded_conflicts().map(|()| None),
        };
        match res {
            Ok(Some(spec)) => specs.push(spec),
            Ok(None) => {}
            Err(err) => combine_error(&mut errors, err),
        }
    }
    if let Some(err) = errors {
        return Err(err);
    }
    check_used_generics(&parsed.generics, &specs)?;

    Ok(emit_partial(parsed, &opts, &specs, config))
}
