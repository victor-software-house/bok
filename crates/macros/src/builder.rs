//! Typestate builder code generation for `#[derive(bok::Builder)]` and
//! `#[bok::builder]`.

mod emit;
mod fn_attr;
#[cfg(test)]
mod fn_tests;
mod setters;
mod spec;
mod state_mod;
#[cfg(test)]
mod tests;

use proc_macro2::TokenStream;
use syn::spanned::Spanned;
use syn::{DeriveInput, Result, parse2};

use self::emit::emit_builder;
use self::spec::BuilderSpec;
use crate::config::CrateConfig;

/// Expands `#[derive(Builder)]` for a named-field struct.
pub(crate) fn expand_derive(input: TokenStream) -> Result<TokenStream> {
    let parsed: DeriveInput = parse2(input)?;
    let config = CrateConfig::for_current_crate(parsed.ident.span())?;
    expand_derive_with_config(&parsed, &config)
}

/// Expands `#[derive(Builder)]` with an explicit [`CrateConfig`].
pub(crate) fn expand_derive_with_config(
    parsed: &DeriveInput,
    config: &CrateConfig,
) -> Result<TokenStream> {
    let spec = BuilderSpec::from_derive(parsed, config)?;
    emit_builder(&spec)
}

/// Expands `#[bok::builder]` for a free function or `impl` block.
pub(crate) fn expand_attr(attr: TokenStream, item: TokenStream) -> Result<TokenStream> {
    let config = CrateConfig::for_current_crate(item.span())?;
    fn_attr::expand_attr_with_config(attr, item, &config)
}

/// Expands `#[bok::builder]` with an explicit [`CrateConfig`].
#[cfg(test)]
pub(crate) fn expand_attr_with_config(
    attr: TokenStream,
    item: TokenStream,
    config: &CrateConfig,
) -> Result<TokenStream> {
    fn_attr::expand_attr_with_config(attr, item, config)
}
