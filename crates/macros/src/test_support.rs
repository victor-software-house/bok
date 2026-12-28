//! Shared test helpers for macro checks.

#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
use insta::Settings;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
use proc_macro2::TokenStream;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
use rstest::Context;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
use syn::File;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
))]
use syn::Result;

#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) fn snapshot_case_settings(ctx: &Context) -> Settings {
    let mut settings = Settings::clone_current();
    if let Some(desc) = ctx.description {
        settings.set_snapshot_suffix(desc);
    }
    settings.set_prepend_module_to_snapshot(false);
    settings
}

#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) fn pretty_tokens(tokens: TokenStream) -> String {
    let file: File = syn::parse2(tokens).expect("expanded tokens parse as a Rust file");
    prettyplease::unparse(&file)
}

#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
))]
pub(crate) fn render_derive_expansion(
    expand: fn(TokenStream) -> Result<TokenStream>,
    source: &str,
) -> String {
    let tokens: TokenStream = source.parse().expect("valid test Rust input");
    let expanded = expand(tokens).expect("macro expansion succeeds");
    pretty_tokens(expanded)
}

#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
))]
pub(crate) fn expand_derive_error(
    expand: fn(TokenStream) -> Result<TokenStream>,
    source: &str,
) -> String {
    let tokens: TokenStream = source.parse().expect("valid test Rust input");
    expand(tokens)
        .expect_err("macro expansion must reject invalid input")
        .to_string()
}
