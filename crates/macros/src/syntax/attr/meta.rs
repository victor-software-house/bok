//! Shared item, doc, name, `#[cfg]`, and `#[deprecated]` helpers.

#[cfg(any(feature = "with", feature = "getter", feature = "builder"))]
use proc_macro2::Span;
use proc_macro2::TokenStream;
#[cfg(any(feature = "with", feature = "getter", feature = "builder"))]
use quote::format_ident;
use quote::quote;
use syn::Attribute;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
use syn::Ident;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
use syn::{Data, DeriveInput, Field, Fields, Result};
#[cfg(any(feature = "with", feature = "getter", feature = "builder"))]
use syn::{Expr, Lit, Meta, parse_str};

#[cfg(any(feature = "with", feature = "getter", feature = "builder"))]
use crate::defaults::is_reserved_bare;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
use crate::error::MacroError;

/// Extracts all `#[deprecated(...)]` attributes from an item or field.
pub(crate) fn deprecated_attrs(attrs: &[Attribute]) -> Vec<Attribute> {
    attrs
        .iter()
        .filter(|attr| attr.path().is_ident("deprecated"))
        .cloned()
        .collect()
}

/// Emits `#[expect(deprecated, reason = "...")]` when `deprecated` is
/// non-empty.
pub(crate) fn expect_deprecated_attr(deprecated: &[Attribute]) -> Option<TokenStream> {
    (!deprecated.is_empty()).then(|| {
        quote! { #[expect(deprecated, reason = "generated impl for deprecated target")] }
    })
}

/// Emits a zero-cost `include_bytes!` rebuild hook for one or more
/// crate-relative paths.
pub(crate) fn emit_dep_tracks(files_rel: &[String]) -> TokenStream {
    if files_rel.is_empty() {
        return TokenStream::new();
    }
    let hooks = files_rel.iter().map(|file_rel| {
        quote! {
            const _: &[u8] = ::core::include_bytes!(
                // ast-grep-ignore: concat-macro
                ::core::concat!(::core::env!("CARGO_MANIFEST_DIR"), "/", #file_rel)
            );
        }
    });
    quote! {
        const _: () = {
            #(#hooks)*
        };
    }
}

/// Emits a zero-cost `include_bytes!` rebuild hook for a single crate file.
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
pub(crate) fn emit_dep_track(file_rel: &str) -> TokenStream {
    emit_dep_tracks(&[file_rel.to_owned()])
}

/// Extracts all `#[cfg(...)]` attributes from an item or field.
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "partial"
))]
pub(crate) fn cfg_attrs(attrs: &[Attribute]) -> Vec<Attribute> {
    attrs
        .iter()
        .filter(|attr| attr.path().is_ident("cfg"))
        .cloned()
        .collect()
}

/// Joins `#[cfg(...)]` attributes into one `all(...)` predicate stream.
#[cfg(feature = "builder")]
pub(crate) fn cfg_pred(attrs: &[Attribute]) -> Option<TokenStream> {
    let preds: Vec<TokenStream> = attrs
        .iter()
        .filter_map(|attr| match &attr.meta {
            Meta::List(list) if attr.path().is_ident("cfg") => Some(list.tokens.clone()),
            Meta::Path(_) | Meta::List(_) | Meta::NameValue(_) => None,
        })
        .collect();
    match preds.as_slice() {
        [] => None,
        [only] => Some(only.clone()),
        many => Some(quote! { all(#(#many),*) }),
    }
}

/// One named struct field paired with its guaranteed identifier.
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
#[derive(Clone, Copy)]
pub(crate) struct NamedField<'a> {
    pub(crate) field: &'a Field,
    pub(crate) ident: &'a Ident,
}

/// Reads named fields from a struct or returns a clear error.
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) fn named_fields<'a>(
    input: &'a DeriveInput,
    derive_name: &str,
) -> Result<Vec<NamedField<'a>>> {
    match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(named) => named
                .named
                .iter()
                .map(|field| {
                    let Some(ident) = field.ident.as_ref() else {
                        return Err(MacroError::InvalidUsage {
                            message: String::from("expected a named struct field"),
                            help: None,
                            span: input.ident.span(),
                        }
                        .into());
                    };
                    Ok(NamedField { field, ident })
                })
                .collect(),
            Fields::Unnamed(_) => Err(MacroError::InvalidUsage {
                message: format!(
                    "`#[derive({derive_name})]` requires a struct with named fields; tuple structs are not supported"
                ),
                help: None,
                span: input.ident.span(),
            }
            .into()),
            Fields::Unit => Err(MacroError::InvalidUsage {
                message: format!(
                    "`#[derive({derive_name})]` requires a struct with named fields; unit structs have no fields"
                ),
                help: None,
                span: input.ident.span(),
            }
            .into()),
        },
        Data::Enum(_) => Err(MacroError::InvalidUsage {
            message: format!(
                "`#[derive({derive_name})]` only supports structs with named fields, not enums"
            ),
            help: None,
            span: input.ident.span(),
        }
        .into()),
        Data::Union(_) => Err(MacroError::InvalidUsage {
            message: format!(
                "`#[derive({derive_name})]` only supports structs with named fields, not unions"
            ),
            help: None,
            span: input.ident.span(),
        }
        .into()),
    }
}

/// Reads the first doc paragraph and any trailing reference-link definitions.
#[cfg(any(feature = "with", feature = "getter", feature = "builder"))]
pub(crate) fn doc_paragraph(attrs: &[Attribute]) -> Vec<String> {
    let raw_lines: Vec<String> = attrs
        .iter()
        .filter_map(|attr| {
            if !attr.path().is_ident("doc") {
                return None;
            }
            let Meta::NameValue(meta) = &attr.meta else {
                return None;
            };
            let Expr::Lit(expr_lit) = &meta.value else {
                return None;
            };
            let Lit::Str(lit) = &expr_lit.lit else {
                return None;
            };
            Some(lit.value())
        })
        .flat_map(|text| text.lines().map(str::to_owned).collect::<Vec<_>>())
        .collect();

    let mut paragraph = Vec::new();
    let mut started = false;
    let mut rest_start = raw_lines.len();
    for (idx, line) in raw_lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if started {
                rest_start = idx + 1;
                break;
            }
            continue;
        }
        started = true;
        paragraph.push(trimmed.to_owned());
    }
    if paragraph.is_empty() {
        return paragraph;
    }

    let ref_defs: Vec<String> = raw_lines
        .get(rest_start..)
        .into_iter()
        .flatten()
        .map(String::as_str)
        .map(str::trim)
        .filter(|trimmed| trimmed.starts_with('[') && trimmed.contains("]:"))
        .map(str::to_owned)
        .collect();

    if !ref_defs.is_empty() {
        paragraph.push(String::new());
        paragraph.extend(ref_defs);
    }
    paragraph
}

/// Strips a leading `r#` raw prefix so `r#type` prints cleanly.
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) fn raw_stem(ident: &Ident) -> String {
    ident.to_string().trim_prefix("r#").to_owned()
}

/// Builds a method name from `prefix` and `stem`, rejecting bare reserved
/// words.
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) fn prefixed_ident(prefix: &str, stem: &str, span: Span) -> Result<Ident> {
    if prefix.is_empty() {
        if is_reserved_bare(stem) {
            return Err(MacroError::InvalidUsage {
                message: format!("cannot generate method `{stem}` without a prefix"),
                help: Some(r#"add a prefix or `#[bok(rename = "...")]`"#),
                span,
            }
            .into());
        }
        if parse_str::<Ident>(stem).is_ok() {
            Ok(Ident::new(stem, span))
        } else {
            Ok(Ident::new_raw(stem, span))
        }
    } else {
        Ok(format_ident!("{prefix}{stem}", span = span))
    }
}

/// Builds a method ident with an optional prefix and suffix.
#[cfg(feature = "getter")]
pub(crate) fn affixed_ident(prefix: &str, stem: &str, suffix: &str, span: Span) -> Result<Ident> {
    if prefix.is_empty() && suffix.is_empty() {
        if is_reserved_bare(stem) {
            return Err(MacroError::InvalidUsage {
                message: format!("cannot generate method `{stem}` without a prefix"),
                help: Some(r#"add a prefix or `#[bok(rename = "...")]`"#),
                span,
            }
            .into());
        }
        return if parse_str::<Ident>(stem).is_ok() {
            Ok(Ident::new(stem, span))
        } else {
            Ok(Ident::new_raw(stem, span))
        };
    }
    Ok(format_ident!("{prefix}{stem}{suffix}", span = span))
}

/// Builds `///` rustdoc lines combining a summary with an optional field doc.
#[cfg(any(feature = "with", feature = "getter", feature = "builder"))]
pub(crate) fn field_docs(stem: &str, doc_lines: &[String], verb: &str, tail: &str) -> Vec<String> {
    let summary = if tail.is_empty() {
        format!(" {verb} `{stem}`.")
    } else {
        format!(" {verb} `{stem}` {tail}.")
    };
    if doc_lines.is_empty() {
        return vec![summary];
    }
    let mut out = Vec::with_capacity(doc_lines.len() + 2);
    out.push(summary);
    out.push(String::new());
    for line in doc_lines {
        if line.is_empty() {
            out.push(String::new());
        } else {
            out.push(format!(" {line}"));
        }
    }
    out
}
