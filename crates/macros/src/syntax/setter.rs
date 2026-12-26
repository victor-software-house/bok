//! Shared setter logic for `With` and `Builder`.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::{Error, ExprClosure, Ident, Pat, PatType, Result, Type};

use crate::attr::{BoolPolicy, FieldMode, FieldOptions, IntoPolicy, IterMode, StructOptions};
use crate::classify::{
    CollectionShape, FieldShape, classify, collection_shape, is_default_into, option_inner,
};

/// How a setter takes its value.
#[derive(Clone, Copy)]
pub(crate) enum Conversion {
    Exact,
    Into,
}

/// Resolved setter shape for one field or param.
pub(crate) enum SetterStrategy {
    Skip,
    Flag,
    Nested(Box<Type>),
    NestedOption(Box<Type>),
    Iter {
        mode: IterMode,
        shape: Box<CollectionShape>,
    },
    CustomWith(Box<ExprClosure>),
    Optional {
        inner: Box<Type>,
        conversion: Conversion,
    },
    Direct {
        ty: Box<Type>,
        conversion: Conversion,
    },
}

/// Picks the setter strategy for one typed field or param.
pub(crate) fn resolve_setter_strategy(
    ty: &Type,
    struct_opts: &StructOptions,
    field_opts: &FieldOptions,
) -> Result<SetterStrategy> {
    if field_opts.skip.is_some() {
        return Ok(SetterStrategy::Skip);
    }
    if let Some((mode, span)) = &field_opts.mode {
        return match mode {
            FieldMode::Nested => Ok(option_inner(ty).map_or_else(
                || SetterStrategy::Nested(Box::new(ty.clone())),
                |inner| SetterStrategy::NestedOption(Box::new(inner.clone())),
            )),
            FieldMode::Iter(iter_mode) => {
                let Some(shape) = collection_shape(ty) else {
                    return Err(Error::new(
                        *span,
                        "`#[bok(iter)]` / `#[bok(iter_into)]` requires a known collection type (`Vec`, `BTreeSet`, `HashSet`, `BTreeMap`, `HashMap`, etc.)",
                    ));
                };
                Ok(SetterStrategy::Iter {
                    mode: *iter_mode,
                    shape: Box::new(shape),
                })
            }
            FieldMode::CustomWith(closure) => {
                Ok(SetterStrategy::CustomWith(Box::new(closure.clone())))
            }
        };
    }

    if matches!(classify(ty), FieldShape::Bool) {
        let policy = field_opts
            .bool_policy
            .map_or(struct_opts.bool_policy, |(policy, _)| policy);
        return Ok(match policy {
            BoolPolicy::Flag => SetterStrategy::Flag,
            BoolPolicy::Param => SetterStrategy::Direct {
                ty: Box::new(ty.clone()),
                conversion: Conversion::Exact,
            },
        });
    }

    if let Some((_, bool_span)) = field_opts.bool_policy {
        return Err(Error::new(
            bool_span,
            "`#[bok(flag)]` and `#[bok(bool_param)]` are only valid on `bool` fields",
        ));
    }

    let into_policy = field_opts
        .into
        .map_or(struct_opts.into, |(policy, _)| policy);
    if let Some(inner) = option_inner(ty) {
        return Ok(SetterStrategy::Optional {
            inner: Box::new(inner.clone()),
            conversion: resolve_conversion(inner, into_policy),
        });
    }
    Ok(SetterStrategy::Direct {
        ty: Box::new(ty.clone()),
        conversion: resolve_conversion(ty, into_policy),
    })
}

/// Picks `Into<T>` or exact `T` for a type.
pub(crate) fn resolve_conversion(ty: &Type, policy: IntoPolicy) -> Conversion {
    match policy {
        IntoPolicy::Smart if is_default_into(ty) => Conversion::Into,
        IntoPolicy::Smart | IntoPolicy::Exact => Conversion::Exact,
        IntoPolicy::Into => Conversion::Into,
    }
}

/// Param type and value expr for a direct setter.
pub(crate) fn direct_param_and_expr(
    ty: &Type,
    conversion: Conversion,
) -> (TokenStream, TokenStream) {
    match conversion {
        Conversion::Into => (
            quote! { impl ::core::convert::Into<#ty> },
            quote! { ::core::convert::Into::into(value) },
        ),
        Conversion::Exact => (quote! { #ty }, quote! { value }),
    }
}

/// Param types and value exprs for `Option<T>` setters.
pub(crate) fn option_params_and_exprs(
    inner: &Type,
    conversion: Conversion,
) -> (TokenStream, TokenStream, TokenStream, TokenStream) {
    match conversion {
        Conversion::Into => (
            quote! { impl ::core::convert::Into<#inner> },
            quote! { ::core::option::Option::Some(::core::convert::Into::into(value)) },
            quote! { ::core::option::Option<impl ::core::convert::Into<#inner>> },
            quote! { ::core::option::Option::map(value, ::core::convert::Into::into) },
        ),
        Conversion::Exact => (
            quote! { #inner },
            quote! { ::core::option::Option::Some(value) },
            quote! { ::core::option::Option<#inner> },
            quote! { value },
        ),
    }
}

/// Param type and collect expr for iter setters.
pub(crate) fn iter_param_and_collect(
    mode: IterMode,
    shape: &CollectionShape,
) -> (TokenStream, TokenStream) {
    match (mode, shape) {
        (IterMode::Exact, CollectionShape::Sequence(elem)) => (
            quote! { impl ::core::iter::IntoIterator<Item = #elem> },
            quote! { ::core::iter::Iterator::collect(::core::iter::IntoIterator::into_iter(items)) },
        ),
        (IterMode::Into, CollectionShape::Sequence(elem)) => (
            quote! { impl ::core::iter::IntoIterator<Item = impl ::core::convert::Into<#elem>> },
            quote! {
                ::core::iter::Iterator::collect(
                    ::core::iter::Iterator::map(
                        ::core::iter::IntoIterator::into_iter(items),
                        ::core::convert::Into::into,
                    )
                )
            },
        ),
        (IterMode::Exact, CollectionShape::Map { key, val }) => (
            quote! { impl ::core::iter::IntoIterator<Item = (#key, #val)> },
            quote! { ::core::iter::Iterator::collect(::core::iter::IntoIterator::into_iter(items)) },
        ),
        (IterMode::Into, CollectionShape::Map { key, val }) => (
            quote! {
                impl ::core::iter::IntoIterator<
                    Item = (impl ::core::convert::Into<#key>, impl ::core::convert::Into<#val>),
                >
            },
            quote! {
                ::core::iter::Iterator::collect(
                    ::core::iter::Iterator::map(
                        ::core::iter::IntoIterator::into_iter(items),
                        |(key, val)| (::core::convert::Into::into(key), ::core::convert::Into::into(val)),
                    )
                )
            },
        ),
    }
}

/// Params and call expr for a custom `with` closure.
pub(crate) fn custom_with_params_and_expr(
    closure: &ExprClosure,
) -> Result<(Vec<TokenStream>, TokenStream)> {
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
