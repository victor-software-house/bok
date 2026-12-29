//! Shared setter logic for `With` and `Builder`.

mod extra;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{Error, Result, Type};

pub(crate) use self::extra::{accum_params_and_stmt, conv_emission};
#[cfg(feature = "with")]
use crate::attr::NestedDefault;
#[cfg(feature = "builder")]
use crate::attr::OverwritePolicy;
use crate::{
    attr::{
        BoolPolicy, ConstMode, FieldConv, FieldMode, FieldOptions, FieldReqPolicy, IntoPolicy,
        StructOptions,
    },
    classify::{
        CollectionShape, FieldShape, classify, collection_shape, is_default_into, option_inner,
    },
    type_pattern::matches_type_pattern,
};

/// How a setter takes one value.
#[derive(Clone, Copy)]
pub(crate) enum Conversion {
    Exact,
    Into,
}

/// Resolved per-field policy after layering crate config, struct defaults,
/// `#[bok(on(...))]`, and field options.
#[derive(Clone)]
pub(crate) struct ResolvedPolicy {
    pub(crate) into: IntoPolicy,
    pub(crate) bool_policy: BoolPolicy,
    pub(crate) required: FieldReqPolicy,
    #[cfg(feature = "builder")]
    pub(crate) overwrite: OverwritePolicy,
    #[cfg(feature = "builder")]
    pub(crate) default_from_on: bool,
    pub(crate) iter_from_on: bool,
    pub(crate) conv_from_on: Option<FieldConv>,
}

/// Effective `const` mode for one field (field `with(const)`/`with(no_const)`
/// overrides struct-level `const`).
pub(crate) fn effective_const_mode(
    struct_opts: &StructOptions,
    field_opts: &FieldOptions,
) -> ConstMode {
    #[cfg(feature = "with")]
    {
        field_opts.const_mode.unwrap_or(struct_opts.const_mode)
    }
    #[cfg(not(feature = "with"))]
    {
        let _ = field_opts;
        struct_opts.const_mode
    }
}

/// Resolves effective field policy from struct defaults, `on(...)`, and field
/// options.
pub(crate) fn resolve_field_policy(
    ty: &Type,
    struct_opts: &StructOptions,
    field_opts: &FieldOptions,
) -> ResolvedPolicy {
    let mut into = if effective_const_mode(struct_opts, field_opts).is_const() {
        IntoPolicy::Exact
    } else {
        struct_opts.into
    };
    let mut bool_policy = struct_opts.bool_policy;
    let mut required = FieldReqPolicy::Infer;
    #[cfg(feature = "builder")]
    let mut overwrite = struct_opts.overwrite;
    #[cfg(feature = "builder")]
    let mut default_from_on = false;
    let mut iter_from_on = false;
    let mut conv_from_on = None;

    for rule in &struct_opts.on_rules {
        if !matches_type_pattern(&rule.pattern, ty) {
            continue;
        }
        if let Some(p) = rule.policies.into {
            into = p;
        }
        if let Some(p) = rule.policies.bool_policy {
            bool_policy = p;
        }
        if rule.policies.required {
            required = FieldReqPolicy::Required;
        }
        #[cfg(feature = "builder")]
        if let Some(ow) = rule.policies.overwrite {
            overwrite = ow;
        }
        #[cfg(feature = "builder")]
        if rule.policies.default {
            default_from_on = true;
        }
        if rule.policies.iter {
            iter_from_on = true;
        }
        if let Some(conv) = &rule.policies.conv {
            conv_from_on = Some(conv.clone());
        }
    }

    if let Some(p) = field_opts.into.copied() {
        into = p;
    }
    if let Some(p) = field_opts.bool_policy.copied() {
        bool_policy = p;
    }
    #[cfg(feature = "builder")]
    if field_opts.required.is_set() {
        required = FieldReqPolicy::Required;
    }
    #[cfg(feature = "builder")]
    if let Some(ow) = field_opts.overwritable.copied() {
        overwrite = ow;
    }

    ResolvedPolicy {
        into,
        bool_policy,
        required,
        #[cfg(feature = "builder")]
        overwrite,
        #[cfg(feature = "builder")]
        default_from_on,
        iter_from_on,
        conv_from_on,
    }
}

/// Resolved setter shape for one field or param.
pub(crate) enum SetterStrategy {
    Skip,
    Flag,
    Nested(Box<Type>),
    NestedOption(Box<Type>),
    Iter {
        into: IntoPolicy,
        shape: Box<CollectionShape>,
    },
    Conv {
        conv: Box<FieldConv>,
        ty: Box<Type>,
    },
    ConvOption {
        conv: Box<FieldConv>,
        inner: Box<Type>,
    },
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
    if field_opts.skip.is_set() {
        return Ok(SetterStrategy::Skip);
    }
    let policy = resolve_field_policy(ty, struct_opts, field_opts);

    if let Some((mode, span)) = field_opts.mode.pair() {
        resolve_explicit_mode(ty, mode, span, &policy)
    } else if is_default_nested_candidate(ty, struct_opts, field_opts) {
        Ok(SetterStrategy::Nested(Box::new(ty.clone())))
    } else if let Some(conv) = &policy.conv_from_on
        && !field_opts.into.is_set()
    {
        Ok(resolve_conv_strategy(ty, conv, policy.required))
    } else if policy.iter_from_on
        && let Some(shape) = collection_shape(ty)
    {
        Ok(SetterStrategy::Iter {
            into: policy.into,
            shape: Box::new(shape),
        })
    } else if matches!(classify(ty), FieldShape::Bool) {
        Ok(match policy.bool_policy {
            BoolPolicy::Flag => SetterStrategy::Flag,
            BoolPolicy::Param => SetterStrategy::Direct {
                ty: Box::new(ty.clone()),
                conversion: Conversion::Exact,
            },
        })
    } else if let Some(bool_span) = field_opts.bool_policy.span() {
        Err(Error::new(
            bool_span,
            "`#[bok(flag)]` and `#[bok(bool_param)]` are only valid on `bool` fields",
        ))
    } else if let Some(inner) = option_inner(ty) {
        if policy.required == FieldReqPolicy::Required {
            let conv = if policy.into == IntoPolicy::Into {
                Conversion::Into
            } else {
                Conversion::Exact
            };
            Ok(SetterStrategy::Direct {
                ty: Box::new(ty.clone()),
                conversion: conv,
            })
        } else {
            Ok(SetterStrategy::Optional {
                inner: Box::new(inner.clone()),
                conversion: resolve_conversion(inner, policy.into),
            })
        }
    } else {
        Ok(SetterStrategy::Direct {
            ty: Box::new(ty.clone()),
            conversion: resolve_conversion(ty, policy.into),
        })
    }
}

#[cfg(feature = "with")]
fn is_default_nested_candidate(
    ty: &Type,
    struct_opts: &StructOptions,
    field_opts: &FieldOptions,
) -> bool {
    struct_opts.nested_default == NestedDefault::Nested
        && !field_opts.no_nested.is_set()
        && !field_opts.into.is_set()
        && !field_opts.bool_policy.is_set()
        && field_opts.accumulators.is_empty()
        && is_nestable_composite(ty)
}

#[cfg(not(feature = "with"))]
const fn is_default_nested_candidate(
    _ty: &Type,
    _struct_opts: &StructOptions,
    _field_opts: &FieldOptions,
) -> bool {
    false
}

#[cfg(feature = "with")]
fn is_nestable_composite(ty: &Type) -> bool {
    matches!(classify(ty), FieldShape::Other) && collection_shape(ty).is_none()
}

fn resolve_explicit_mode(
    ty: &Type,
    mode: &FieldMode,
    span: Span,
    policy: &ResolvedPolicy,
) -> Result<SetterStrategy> {
    match mode {
        FieldMode::Nested => Ok(option_inner(ty).map_or_else(
            || SetterStrategy::Nested(Box::new(ty.clone())),
            |inner| SetterStrategy::NestedOption(Box::new(inner.clone())),
        )),
        FieldMode::Iter => {
            let Some(shape) = collection_shape(ty) else {
                return Err(Error::new(
                    span,
                    "`#[bok(iter)]` requires a known collection type (`Vec`, `BTreeSet`, `HashSet`, `BTreeMap`, `HashMap`, etc.)",
                ));
            };
            Ok(SetterStrategy::Iter {
                into: policy.into,
                shape: Box::new(shape),
            })
        }
        FieldMode::Conv(conv) => Ok(resolve_conv_strategy(ty, conv, policy.required)),
    }
}

fn resolve_conv_strategy(ty: &Type, conv: &FieldConv, required: FieldReqPolicy) -> SetterStrategy {
    if required == FieldReqPolicy::Infer
        && let Some(inner) = option_inner(ty)
    {
        SetterStrategy::ConvOption {
            conv: Box::new(conv.clone()),
            inner: Box::new(inner.clone()),
        }
    } else {
        SetterStrategy::Conv {
            conv: Box::new(conv.clone()),
            ty: Box::new(ty.clone()),
        }
    }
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

/// Param type and collect expr for composable `#[bok(iter)]` setters.
pub(crate) fn iter_param_and_collect(
    into_policy: IntoPolicy,
    shape: &CollectionShape,
) -> (TokenStream, TokenStream) {
    match shape {
        CollectionShape::Sequence(elem) => match resolve_conversion(elem, into_policy) {
            Conversion::Exact => (
                quote! { impl ::core::iter::IntoIterator<Item = #elem> },
                quote! { ::core::iter::Iterator::collect(::core::iter::IntoIterator::into_iter(items)) },
            ),
            Conversion::Into => (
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
        },
        CollectionShape::Map { key, val } => {
            let key_conv = resolve_conversion(key, into_policy);
            let val_conv = resolve_conversion(val, into_policy);
            let k_ty = match key_conv {
                Conversion::Into => quote! { impl ::core::convert::Into<#key> },
                Conversion::Exact => quote! { #key },
            };
            let v_ty = match val_conv {
                Conversion::Into => quote! { impl ::core::convert::Into<#val> },
                Conversion::Exact => quote! { #val },
            };
            let collect = match (key_conv, val_conv) {
                (Conversion::Exact, Conversion::Exact) => quote! {
                    ::core::iter::Iterator::collect(::core::iter::IntoIterator::into_iter(items))
                },
                (Conversion::Into, Conversion::Exact) => quote! {
                    ::core::iter::Iterator::collect(
                        ::core::iter::Iterator::map(
                            ::core::iter::IntoIterator::into_iter(items),
                            |(key, val)| (::core::convert::Into::into(key), val),
                        )
                    )
                },
                (Conversion::Exact, Conversion::Into) => quote! {
                    ::core::iter::Iterator::collect(
                        ::core::iter::Iterator::map(
                            ::core::iter::IntoIterator::into_iter(items),
                            |(key, val)| (key, ::core::convert::Into::into(val)),
                        )
                    )
                },
                (Conversion::Into, Conversion::Into) => quote! {
                    ::core::iter::Iterator::collect(
                        ::core::iter::Iterator::map(
                            ::core::iter::IntoIterator::into_iter(items),
                            |(key, val)| (::core::convert::Into::into(key), ::core::convert::Into::into(val)),
                        )
                    )
                },
            };
            (
                quote! { impl ::core::iter::IntoIterator<Item = (#k_ty, #v_ty)> },
                collect,
            )
        }
    }
}
