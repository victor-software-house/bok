//! Builds `with` and push code.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::{Error, ExprClosure, Ident, Pat, PatType, Result, Type};

use super::{Conversion, direct_param_and_expr};
use crate::attr::{AccumConv, AccumOp, CustomWithTarget, PushSpec, WithPathTarget};
use crate::classify::{CollectionShape, collection_append, collection_shape, is_result_path};
use crate::defaults::AppendMethod;

/// Pieces for one `#[bok(with = ...)]` setter.
pub(crate) struct CustomWithEmission {
    pub(crate) extra_generics: TokenStream,
    pub(crate) params: Vec<TokenStream>,
    pub(crate) value_expr: TokenStream,
    pub(crate) fallible_err: Option<TokenStream>,
}

/// Builds signature and value code for `with = ...`.
pub(crate) fn custom_with_emission(
    target: &CustomWithTarget,
    value_ty: &Type,
) -> Result<CustomWithEmission> {
    match target {
        CustomWithTarget::Closure {
            closure,
            fallible_err,
        } => {
            let (params, raw_expr) = custom_with_closure_parts(closure)?;
            let (value_expr, err_tokens) = match fallible_err {
                Some(err_ty) if !is_result_path(value_ty) => {
                    (quote! { #raw_expr? }, Some(quote! { #err_ty }))
                }
                Some(_) | None => (raw_expr, None),
            };
            Ok(CustomWithEmission {
                extra_generics: TokenStream::new(),
                params,
                value_expr,
                fallible_err: err_tokens,
            })
        }
        CustomWithTarget::WellKnownPath { target, span } => {
            custom_with_path_parts(*target, value_ty, *span)
        }
    }
}

fn custom_with_closure_parts(closure: &ExprClosure) -> Result<(Vec<TokenStream>, TokenStream)> {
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
                "`#[bok(with = |...| ...)]` requires explicit parameter types (e.g. `|a: T, b: U| ...`)",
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

fn custom_with_path_parts(
    target: WithPathTarget,
    value_ty: &Type,
    span: Span,
) -> Result<CustomWithEmission> {
    match target {
        WithPathTarget::FromIterator => {
            let Some(shape) = collection_shape(value_ty) else {
                return Err(Error::new(
                    span,
                    "`#[bok(with = FromIterator::from_iter)]` requires a known collection type",
                ));
            };
            let param_ty = match shape {
                CollectionShape::Sequence(elem) => {
                    quote! { impl ::core::iter::IntoIterator<Item = #elem> }
                }
                CollectionShape::Map { key, val } => {
                    quote! { impl ::core::iter::IntoIterator<Item = (#key, #val)> }
                }
            };
            Ok(CustomWithEmission {
                extra_generics: TokenStream::new(),
                params: vec![quote! { items: #param_ty }],
                value_expr: quote! { ::core::iter::FromIterator::from_iter(items) },
                fallible_err: None,
            })
        }
        WithPathTarget::From => Ok(CustomWithEmission {
            extra_generics: TokenStream::new(),
            params: vec![quote! { value: impl ::core::convert::Into<#value_ty> }],
            value_expr: quote! { ::core::convert::Into::into(value) },
            fallible_err: None,
        }),
        WithPathTarget::TryFrom => Ok(CustomWithEmission {
            extra_generics: quote! { <__BokErr> },
            params: vec![quote! {
                value: impl ::core::convert::TryInto<#value_ty, Error = __BokErr>
            }],
            value_expr: quote! { ::core::convert::TryInto::try_into(value)? },
            fallible_err: Some(quote! { __BokErr }),
        }),
        WithPathTarget::FromStr => Ok(CustomWithEmission {
            extra_generics: TokenStream::new(),
            params: vec![quote! { value: &str }],
            value_expr: quote! { <#value_ty as ::core::str::FromStr>::from_str(value)? },
            fallible_err: Some(quote! { <#value_ty as ::core::str::FromStr>::Err }),
        }),
        WithPathTarget::Clone => Ok(CustomWithEmission {
            extra_generics: TokenStream::new(),
            params: vec![quote! { value: &#value_ty }],
            value_expr: quote! { ::core::clone::Clone::clone(value) },
            fallible_err: None,
        }),
    }
}

/// Builds args and body code for one `push` or `insert` method.
pub(crate) fn accum_params_and_stmt(
    ty: &Type,
    spec: &PushSpec,
    target_expr: &TokenStream,
) -> Result<(Vec<TokenStream>, TokenStream)> {
    let Some((method, shape)) = collection_append(ty) else {
        return Err(Error::new(
            spec.span,
            "`#[bok(push/insert)]` requires a known sequence or map collection type",
        ));
    };
    let conv = match spec.conv {
        AccumConv::Into => Conversion::Into,
        AccumConv::Exact => Conversion::Exact,
    };
    match (spec.op, method, shape) {
        (AccumOp::Push, AppendMethod::Push, CollectionShape::Sequence(elem)) => {
            let (pty, expr) = direct_param_and_expr(&elem, conv);
            Ok((
                vec![quote! { value: #pty }],
                quote! { #target_expr.push(#expr); },
            ))
        }
        (AccumOp::Push, AppendMethod::PushBack, CollectionShape::Sequence(elem)) => {
            let (pty, expr) = direct_param_and_expr(&elem, conv);
            Ok((
                vec![quote! { value: #pty }],
                quote! { #target_expr.push_back(#expr); },
            ))
        }
        (AccumOp::Push, AppendMethod::InsertSet, CollectionShape::Sequence(elem)) => {
            let (pty, expr) = direct_param_and_expr(&elem, conv);
            Ok((
                vec![quote! { value: #pty }],
                quote! { #target_expr.insert(#expr); },
            ))
        }
        (AccumOp::Insert, AppendMethod::InsertMap, CollectionShape::Map { key, val }) => {
            let (k_ty, k_expr) = match spec.conv {
                AccumConv::Into => (
                    quote! { impl ::core::convert::Into<#key> },
                    quote! { ::core::convert::Into::into(key) },
                ),
                AccumConv::Exact => (quote! { #key }, quote! { key }),
            };
            let (v_ty, v_expr) = match spec.conv {
                AccumConv::Into => (
                    quote! { impl ::core::convert::Into<#val> },
                    quote! { ::core::convert::Into::into(value) },
                ),
                AccumConv::Exact => (quote! { #val }, quote! { value }),
            };
            Ok((
                vec![quote! { key: #k_ty }, quote! { value: #v_ty }],
                quote! { #target_expr.insert(#k_expr, #v_expr); },
            ))
        }
        (
            AccumOp::Push,
            AppendMethod::InsertMap,
            CollectionShape::Map { key: _, val: _ } | CollectionShape::Sequence(_),
        ) => Err(Error::new(
            spec.span,
            r#"use `#[bok(insert = "...")]` or `#[bok(insert_into = "...")]` for map collections"#,
        )),
        (
            AccumOp::Insert,
            AppendMethod::Push | AppendMethod::PushBack | AppendMethod::InsertSet,
            CollectionShape::Sequence(_) | CollectionShape::Map { key: _, val: _ },
        ) => Err(Error::new(
            spec.span,
            r#"use `#[bok(push = "...")]` or `#[bok(push_into = "...")]` for sequence collections"#,
        )),
        (
            AccumOp::Push,
            AppendMethod::Push | AppendMethod::PushBack | AppendMethod::InsertSet,
            CollectionShape::Map { key: _, val: _ },
        )
        | (AccumOp::Insert, AppendMethod::InsertMap, CollectionShape::Sequence(_)) => Err(
            Error::new(spec.span, "`#[bok(push/insert)]` collection shape mismatch"),
        ),
    }
}
