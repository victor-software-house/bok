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
#[cfg(feature = "enum-str")]
mod enum_str;
#[cfg(any(feature = "with", feature = "enum-str"))]
mod suggest;
#[cfg(feature = "with")]
mod with;

#[cfg(any(feature = "with", feature = "enum-str"))]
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

/// Derives `const fn as_str`, `AsRef<str>`, `Display`, and `FromStr` for unit
/// enums.
///
/// Configure case conversion, aliases, and trait opt-outs with `#[bok(...)]`.
#[cfg(feature = "enum-str")]
#[proc_macro_derive(EnumStr, attributes(bok))]
pub fn derive_enum_str(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    enum_str::expand(input.into())
        .unwrap_or_else(Error::into_compile_error)
        .into()
}
