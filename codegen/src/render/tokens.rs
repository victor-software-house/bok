//! Helpers to parse and emit `syn` and `quote!` tokens.

use proc_macro2::{Ident, Literal, TokenStream};
use quote::quote;
use syn::parse::Parse;
use syn::{Expr, LitStr, Meta, Path, Type, parse_str};

use crate::error::CodegenError;

fn parse_snippet<T: Parse>(
    syntax: &'static str,
    raw: &str,
    context: &str,
) -> Result<T, CodegenError> {
    parse_str(raw).map_err(|source| CodegenError::ParseSnippet {
        syntax,
        context: context.to_owned(),
        snippet: raw.to_owned(),
        source,
    })
}

pub(super) fn parse_ident(raw: &str, context: &str) -> Result<Ident, CodegenError> {
    parse_snippet("identifier", raw, context)
}

pub(super) fn parse_ty(raw: &str, context: &str) -> Result<Type, CodegenError> {
    parse_snippet("type", raw, context)
}

pub(super) fn parse_expr(raw: &str, context: &str) -> Result<Expr, CodegenError> {
    parse_snippet("expression", raw, context)
}

pub(super) fn parse_path(raw: &str, context: &str) -> Result<Path, CodegenError> {
    parse_snippet("path", raw, context)
}

pub(super) fn parse_cfg(raw: &str, context: &str) -> Result<Meta, CodegenError> {
    parse_snippet("cfg predicate", raw, context)
}

pub(super) fn opt_cfg_attr(
    raw: Option<&str>,
    context: &str,
) -> Result<Option<TokenStream>, CodegenError> {
    raw.map(|expr| {
        let meta = parse_cfg(expr, context)?;
        Ok(quote! { #[cfg(#meta)] })
    })
    .transpose()
}

pub(super) fn doc_attr(text: &str) -> TokenStream {
    let padded = format!(" {text}");
    quote! { #[doc = #padded] }
}

pub(super) fn raw_str_lit(text: &str, context: &str) -> Result<LitStr, CodegenError> {
    let raw = if text.contains('"') {
        format!(r##"r#"{text}"#"##)
    } else {
        format!(r#"r"{text}""#)
    };
    parse_snippet("raw string literal", &raw, context)
}

pub(super) fn str_or_pattern(items: &[String]) -> TokenStream {
    quote! { #(#items)|* }
}

pub(super) fn unsuffixed_u64(value: u64) -> Literal {
    Literal::u64_unsuffixed(value)
}
