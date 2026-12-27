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
use self::parse::{parse_field_spec, parse_struct_options};
use crate::attr::named_fields;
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
    let mut specs = Vec::with_capacity(fields.len());
    let mut errors: Option<Error> = None;

    for field in fields {
        match parse_field_spec(field, &opts) {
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
