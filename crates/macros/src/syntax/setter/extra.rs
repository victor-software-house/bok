//! Code builders for `try_into`, `from_str`, `clone`, `map`, and `each`.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::{Error, ExprClosure, Ident, Pat, PatType, Result, Type};

use super::{Conversion, direct_param_and_expr, resolve_conversion};
use crate::attr::{EachSpec, FieldConv, IntoPolicy};
use crate::classify::{CollectionShape, collection_append, is_result_path};
use crate::defaults::AppendMethod;

/// Code pieces for one `try_into`, `from_str`, `clone`, or `map` setter.
pub(crate) struct ConvEmission {
    pub(crate) extra_generics: TokenStream,
    pub(crate) params: Vec<TokenStream>,
    pub(crate) value_expr: TokenStream,
    pub(crate) fallible_err: Option<TokenStream>,
}

/// Builds signature and value expression for one [`FieldConv`].
pub(crate) fn conv_emission(conv: &FieldConv, value_ty: &Type) -> Result<ConvEmission> {
    match conv {
        FieldConv::Map {
            closure,
            fallible_err,
        } => {
            let (params, raw_expr) = map_closure_parts(closure)?;
            let (value_expr, err_tokens) = match fallible_err {
                Some(err_ty) if !is_result_path(value_ty) => {
                    (quote! { #raw_expr? }, Some(quote! { #err_ty }))
                }
                Some(_) | None => (raw_expr, None),
            };
            Ok(ConvEmission {
                extra_generics: TokenStream::new(),
                params,
                value_expr,
                fallible_err: err_tokens,
            })
        }
        FieldConv::TryInto => Ok(ConvEmission {
            extra_generics: quote! { <__BokErr> },
            params: vec![quote! {
                value: impl ::core::convert::TryInto<#value_ty, Error = __BokErr>
            }],
            value_expr: quote! { ::core::convert::TryInto::try_into(value)? },
            fallible_err: Some(quote! { __BokErr }),
        }),
        FieldConv::FromStr => Ok(ConvEmission {
            extra_generics: TokenStream::new(),
            params: vec![quote! { value: &str }],
            value_expr: quote! { <#value_ty as ::core::str::FromStr>::from_str(value)? },
            fallible_err: Some(quote! { <#value_ty as ::core::str::FromStr>::Err }),
        }),
        FieldConv::Clone => Ok(ConvEmission {
            extra_generics: TokenStream::new(),
            params: vec![quote! { value: &#value_ty }],
            value_expr: quote! { ::core::clone::Clone::clone(value) },
            fallible_err: None,
        }),
    }
}

fn map_closure_parts(closure: &ExprClosure) -> Result<(Vec<TokenStream>, TokenStream)> {
    let mut params = Vec::with_capacity(closure.inputs.len());
    let mut arg_names: Vec<Ident> = Vec::with_capacity(closure.inputs.len());
    for (index, input) in closure.inputs.iter().enumerate() {
        let Pat::Type(PatType {
            pat,
            ty,
            attrs: _,
            colon_token: _,
        }) = input
        else {
            return Err(Error::new(
                input.span(),
                "`#[bok(map = |...| ...)]` requires explicit parameter types (e.g. `|a: T, b: U| ...`)",
            ));
        };
        let arg = if let Pat::Ident(pat_ident) = pat.as_ref() {
            pat_ident.ident.clone()
        } else {
            format_ident!("__bok_arg_{index}", span = pat.span())
        };
        params.push(quote! { #arg: #ty });
        arg_names.push(arg);
    }
    let expr = quote! { ::core::convert::identity(#closure)(#(#arg_names),*) };
    Ok((params, expr))
}

/// Builds args and body for one `#[bok(each = "...")]` list or map method.
pub(crate) fn accum_params_and_stmt(
    ty: &Type,
    spec: &EachSpec,
    into_policy: IntoPolicy,
    target_expr: &TokenStream,
) -> Result<(Vec<TokenStream>, TokenStream)> {
    let Some((method, shape)) = collection_append(ty) else {
        return Err(Error::new(
            spec.span,
            r#"`#[bok(each = "...")]` requires a known sequence or map collection type"#,
        ));
    };
    match (method, shape) {
        (AppendMethod::Push, CollectionShape::Sequence(elem)) => {
            let conv = resolve_conversion(&elem, into_policy);
            let (pty, expr) = direct_param_and_expr(&elem, conv);
            Ok((
                vec![quote! { value: #pty }],
                quote! { #target_expr.push(#expr); },
            ))
        }
        (AppendMethod::PushBack, CollectionShape::Sequence(elem)) => {
            let conv = resolve_conversion(&elem, into_policy);
            let (pty, expr) = direct_param_and_expr(&elem, conv);
            Ok((
                vec![quote! { value: #pty }],
                quote! { #target_expr.push_back(#expr); },
            ))
        }
        (AppendMethod::InsertSet, CollectionShape::Sequence(elem)) => {
            let conv = resolve_conversion(&elem, into_policy);
            let (pty, expr) = direct_param_and_expr(&elem, conv);
            Ok((
                vec![quote! { value: #pty }],
                quote! { #target_expr.insert(#expr); },
            ))
        }
        (AppendMethod::InsertMap, CollectionShape::Map { key, val }) => {
            let (k_ty, k_expr) = match resolve_conversion(&key, into_policy) {
                Conversion::Into => (
                    quote! { impl ::core::convert::Into<#key> },
                    quote! { ::core::convert::Into::into(key) },
                ),
                Conversion::Exact => (quote! { #key }, quote! { key }),
            };
            let (v_ty, v_expr) = match resolve_conversion(&val, into_policy) {
                Conversion::Into => (
                    quote! { impl ::core::convert::Into<#val> },
                    quote! { ::core::convert::Into::into(value) },
                ),
                Conversion::Exact => (quote! { #val }, quote! { value }),
            };
            Ok((
                vec![quote! { key: #k_ty }, quote! { value: #v_ty }],
                quote! { #target_expr.insert(#k_expr, #v_expr); },
            ))
        }
        (
            AppendMethod::Push | AppendMethod::PushBack | AppendMethod::InsertSet,
            CollectionShape::Map { key: _, val: _ },
        )
        | (AppendMethod::InsertMap, CollectionShape::Sequence(_)) => Err(Error::new(
            spec.span,
            r#"`#[bok(each = "...")]` collection shape mismatch"#,
        )),
    }
}
