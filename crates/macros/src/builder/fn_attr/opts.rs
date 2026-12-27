//! Option parsing for `#[bok::builder(...)]` and `#[builder(...)]`.

use proc_macro2::TokenStream;
use syn::{Attribute, Result};

use crate::attr::StructOptions;
use crate::config::CrateConfig;
use crate::error::MacroError;

/// Parses attribute arguments from `#[bok::builder(...)]` layered over
/// `config`.
pub(crate) fn parse_fn_builder_opts(
    tokens: TokenStream,
    config: &CrateConfig,
) -> Result<StructOptions> {
    StructOptions::parse_fn_builder(tokens, config)
}

/// Rejects per-method naming options placed on an `impl` block.
pub(crate) fn reject_impl_block_naming_opts(opts: &StructOptions) -> Result<()> {
    for (name, ident) in [
        ("builder_name", opts.builder_name.as_ref()),
        ("state_mod", opts.state_mod.as_ref()),
        ("start_fn", opts.start_fn.as_ref()),
    ] {
        if let Some(id) = ident {
            return Err(MacroError::InvalidUsage {
                message: format!(
                    "`{name}` must be set on individual `#[builder(...)]` methods, not on the `impl` block"
                ),
                help: None,
                span: id.span(),
            }
            .into());
        }
    }
    Ok(())
}

/// Parses method-level `#[builder(...)]` options on top of `base`.
pub(crate) fn parse_method_attr_opts(
    attr: &Attribute,
    base: &StructOptions,
) -> Result<StructOptions> {
    StructOptions::parse_method_attr(attr, base)
}
