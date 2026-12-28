//! Proc macros for `bok`.
//!
//! Depend on `bok` directly instead of calling `bok-macros`.
//! Each derive lives behind its own additive feature.

#![cfg_attr(docsrs, feature(doc_cfg))]

#[cfg(feature = "builder")]
mod builder;
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
mod defaults_derive;
#[cfg(feature = "enum-str")]
mod enum_str;
#[cfg(feature = "getter")]
mod getter;
#[cfg(feature = "partial")]
mod partial;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
mod syntax;
#[cfg(test)]
mod test_support;
#[cfg(feature = "with")]
mod with;

#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
use syn::Error;

#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) use self::syntax::attr;
#[cfg(any(
    feature = "enum-str",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) use self::syntax::case;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) use self::syntax::classify;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) use self::syntax::config;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) use self::syntax::defaults;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) use self::syntax::error;
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) use self::syntax::setter;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) use self::syntax::type_pattern;
#[cfg(all(
    test,
    any(
        feature = "with",
        feature = "getter",
        feature = "builder",
        feature = "enum-str",
    )
))]
pub(crate) use self::test_support::{expand_derive_error, render_derive_expansion};
#[cfg(all(
    test,
    any(
        feature = "with",
        feature = "getter",
        feature = "builder",
        feature = "enum-str",
        feature = "defaults-toml",
        feature = "defaults-yaml",
        feature = "partial"
    )
))]
pub(crate) use self::test_support::{pretty_tokens, snapshot_case_settings};

/// Derives a typestate builder and `.to_builder()` for named-field structs.
///
/// Configure defaults at the struct or field level with `#[bok(...)]`.
#[cfg(feature = "builder")]
#[proc_macro_derive(Builder, attributes(bok))]
pub fn derive_builder(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    builder::expand_derive(input.into())
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// Generates a typestate builder for a free function or inherent `impl` block.
///
/// Place `#[bok::builder]` on a free function or an inherent `impl` block
/// whose builder methods carry `#[builder]`, and customize parameters with
/// `#[bok(...)]`.
#[cfg(feature = "builder")]
#[proc_macro_attribute]
pub fn builder(
    attr: proc_macro::TokenStream,
    item: proc_macro::TokenStream,
) -> proc_macro::TokenStream {
    builder::expand_attr(attr.into(), item.into())
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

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

/// Derives field readers (`foo()`, optional `foo_mut()`) with no `get_` prefix.
///
/// Configure defaults at the struct or field level with `#[bok(...)]`.
#[cfg(feature = "getter")]
#[proc_macro_derive(Getter, attributes(bok))]
pub fn derive_getter(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    getter::expand(input.into())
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

/// Derives compile-time defaults from a TOML or YAML file.
///
/// Parses the file at build time using `defaults-toml` or `defaults-yaml`.
/// Emits pure Rust `Default` or `const` values with no parser at run time.
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
#[proc_macro_derive(Defaults, attributes(bok))]
pub fn derive_defaults(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    defaults_derive::expand(input.into())
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// Derives a companion `Partial<Name>` overlay struct with optional fields,
/// `.apply_to()`, `.merge()`, `.merged()`, `.is_empty()`, and
/// `Target::apply_partial()` / `Target::with_partial()`.
///
/// Configure the generated name, derives, forwarded attributes, nested
/// partials, and `Option<T>` wrapping with `#[bok(partial(...))]`.
#[cfg(feature = "partial")]
#[proc_macro_derive(Partial, attributes(bok))]
pub fn derive_partial(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    partial::expand(input.into())
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "enum-str",
    feature = "partial"
))]
pub(crate) fn expand_derive_with_config(
    input: proc_macro2::TokenStream,
    expand: fn(&syn::DeriveInput, &config::CrateConfig) -> syn::Result<proc_macro2::TokenStream>,
) -> syn::Result<proc_macro2::TokenStream> {
    use config::CrateConfig;

    let parsed: syn::DeriveInput = syn::parse2(input)?;
    let cfg = CrateConfig::for_current_crate(parsed.ident.span())?;
    expand(&parsed, &cfg)
}
