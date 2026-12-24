//! Procedural macros for the `bok` crate.
//!
//! Consumers should depend on `bok` directly instead of calling `bok-macros`.
//! Each macro family is gated behind its own additive feature (`builder`,
//! `with`, `getters`, `enum-str`).

#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "with")]
mod attr;
#[cfg(feature = "with")]
mod classify;
#[cfg(feature = "with")]
mod with;

#[cfg(feature = "with")]
use syn::Error;

/// Derives fluent consuming `with_*` update methods for named-field structs.
///
/// Configure defaults at the struct or field level with `#[bok(...)]`.
#[cfg(feature = "with")]
#[proc_macro_derive(With, attributes(bok))]
pub fn derive_with(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    with::expand(input.into())
        .unwrap_or_else(Error::into_compile_error)
        .into()
}
