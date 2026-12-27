//! Shared setter logic for `With` and `Builder`.

mod extra;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{Error, Result, Type};

pub(crate) use self::extra::{accum_params_and_stmt, custom_with_emission};
#[cfg(feature = "with")]
use crate::attr::NestedDefault;
#[cfg(feature = "builder")]
use crate::attr::OverwritePolicy;
use crate::attr::{
    BoolPolicy, BoolSetterPolicy, CustomWithTarget, FieldMode, FieldOptions, FieldReqPolicy,
    IntoPolicy, IterMode, StructOptions,
};
use crate::classify::{
    CollectionShape, FieldShape, classify, collection_shape, is_default_into, option_inner,
};
use crate::type_pattern::matches_type_pattern;

/// How a setter takes its value.
#[derive(Clone, Copy)]
pub(crate) enum Conversion {
    Exact,
    Into,
}

/// Resolved per-field policy after layering `#[bok(on(...))]` and field opts.
#[derive(Clone, Copy)]
pub(crate) struct ResolvedPolicy {
    pub(crate) into: IntoPolicy,
    pub(crate) bool_policy: BoolPolicy,
    pub(crate) required: FieldReqPolicy,
    #[cfg(feature = "builder")]
    pub(crate) overwrite: OverwritePolicy,
    pub(crate) iter_from_on: Option<IterMode>,
    pub(crate) bool_setter: BoolSetterPolicy,
}

/// Resolves effective field policy from struct defaults, `on(...)`, and field
/// options.
pub(crate) fn resolve_field_policy(
    ty: &Type,
    struct_opts: &StructOptions,
    field_opts: &FieldOptions,
) -> ResolvedPolicy {
    let mut into = if struct_opts.const_mode.is_const() {
        IntoPolicy::Exact
    } else {
        struct_opts.into
    };
    let mut bool_policy = struct_opts.bool_policy;
    let mut required = FieldReqPolicy::Infer;
    #[cfg(feature = "builder")]
    let mut overwrite = struct_opts.overwrite;
    let mut iter_from_on = None;
    let mut bool_setter = struct_opts.bool_setter;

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
        if rule.policies.overwritable {
            overwrite = OverwritePolicy::Overwritable;
        }
        if let Some(mode) = rule.policies.iter {
            iter_from_on = Some(mode);
        }
        if rule.policies.no_bool_setter {
            bool_setter = BoolSetterPolicy::Omit;
        }
    }

    if let Some((p, _)) = field_opts.into {
        into = p;
    }
    if let Some((p, _)) = field_opts.bool_policy {
        bool_policy = p;
    }
    #[cfg(feature = "builder")]
    if field_opts.required.is_some() {
        required = FieldReqPolicy::Required;
    }
    #[cfg(feature = "builder")]
    if field_opts.overwritable.is_some() {
        overwrite = OverwritePolicy::Overwritable;
    }
    if field_opts.no_bool_setter.is_some() {
        bool_setter = BoolSetterPolicy::Omit;
    }

    ResolvedPolicy {
        into,
        bool_policy,
        required,
        #[cfg(feature = "builder")]
        overwrite,
        iter_from_on,
        bool_setter,
    }
}

/// Resolved setter shape for one field or param.
pub(crate) enum SetterStrategy {
    Skip,
    Flag {
        bool_setter: BoolSetterPolicy,
    },
    Nested(Box<Type>),
    NestedOption(Box<Type>),
    Iter {
        mode: IterMode,
        shape: Box<CollectionShape>,
    },
    CustomWith {
        target: Box<CustomWithTarget>,
        ty: Box<Type>,
    },
    CustomWithOption {
        target: Box<CustomWithTarget>,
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
    if field_opts.skip.is_some() {
        return Ok(SetterStrategy::Skip);
    }
    let policy = resolve_field_policy(ty, struct_opts, field_opts);

    if let Some((mode, span)) = &field_opts.mode {
        return resolve_explicit_mode(ty, mode, *span, policy.required);
    }

    #[cfg(feature = "with")]
    if struct_opts.nested_default == NestedDefault::Nested
        && field_opts.no_nested.is_none()
        && field_opts.into.is_none()
        && field_opts.bool_policy.is_none()
        && field_opts.accumulators.is_empty()
        && is_nestable_composite(ty)
    {
        return Ok(option_inner(ty).map_or_else(
            || SetterStrategy::Nested(Box::new(ty.clone())),
            |inner| SetterStrategy::NestedOption(Box::new(inner.clone())),
        ));
    }

    if let Some(iter_mode) = policy.iter_from_on
        && let Some(shape) = collection_shape(ty)
    {
        return Ok(SetterStrategy::Iter {
            mode: iter_mode,
            shape: Box::new(shape),
        });
    }

    if matches!(classify(ty), FieldShape::Bool) {
        return Ok(match policy.bool_policy {
            BoolPolicy::Flag => SetterStrategy::Flag {
                bool_setter: policy.bool_setter,
            },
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

    if let Some(inner) = option_inner(ty) {
        if policy.required == FieldReqPolicy::Required {
            let conv = if policy.into == IntoPolicy::Into {
                Conversion::Into
            } else {
                Conversion::Exact
            };
            return Ok(SetterStrategy::Direct {
                ty: Box::new(ty.clone()),
                conversion: conv,
            });
        }
        return Ok(SetterStrategy::Optional {
            inner: Box::new(inner.clone()),
            conversion: resolve_conversion(inner, policy.into),
        });
    }
    Ok(SetterStrategy::Direct {
        ty: Box::new(ty.clone()),
        conversion: resolve_conversion(ty, policy.into),
    })
}

#[cfg(feature = "with")]
fn is_nestable_composite(ty: &Type) -> bool {
    match classify(ty) {
        FieldShape::Other => collection_shape(ty).is_none(),
        FieldShape::Option(inner) => {
            matches!(classify(inner), FieldShape::Other) && collection_shape(inner).is_none()
        }
        #[cfg(any(feature = "getters", feature = "builder"))]
        FieldShape::Vec(_) => false,
        FieldShape::Bool
        | FieldShape::CopyPrim
        | FieldShape::OwnedString
        | FieldShape::OwnedPath
        | FieldShape::Reference => false,
    }
}

fn resolve_explicit_mode(
    ty: &Type,
    mode: &FieldMode,
    span: Span,
    required: FieldReqPolicy,
) -> Result<SetterStrategy> {
    match mode {
        FieldMode::Nested => Ok(option_inner(ty).map_or_else(
            || SetterStrategy::Nested(Box::new(ty.clone())),
            |inner| SetterStrategy::NestedOption(Box::new(inner.clone())),
        )),
        FieldMode::Iter(iter_mode) => {
            let Some(shape) = collection_shape(ty) else {
                return Err(Error::new(
                    span,
                    "`#[bok(iter)]` / `#[bok(iter_into)]` requires a known collection type (`Vec`, `BTreeSet`, `HashSet`, `BTreeMap`, `HashMap`, etc.)",
                ));
            };
            Ok(SetterStrategy::Iter {
                mode: *iter_mode,
                shape: Box::new(shape),
            })
        }
        FieldMode::CustomWith(target) => {
            if required == FieldReqPolicy::Infer
                && let Some(inner) = option_inner(ty)
            {
                Ok(SetterStrategy::CustomWithOption {
                    target: target.clone(),
                    inner: Box::new(inner.clone()),
                })
            } else {
                Ok(SetterStrategy::CustomWith {
                    target: target.clone(),
                    ty: Box::new(ty.clone()),
                })
            }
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
