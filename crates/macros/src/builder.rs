//! Typestate builder code generation for `#[derive(bok::Builder)]`.

mod emit;
mod setters;
mod spec;
mod state_mod;
#[cfg(test)]
mod tests;

use proc_macro2::TokenStream;
use syn::{DeriveInput, Result, parse2};

use self::emit::emit_builder;
use self::spec::BuilderSpec;

/// Expands `#[derive(Builder)]` for a named-field struct.
pub(crate) fn expand_derive(input: TokenStream) -> Result<TokenStream> {
    let parsed: DeriveInput = parse2(input)?;
    let spec = BuilderSpec::from_derive(&parsed)?;
    emit_builder(&spec)
}
