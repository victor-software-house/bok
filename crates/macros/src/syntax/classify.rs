//! Syntactic Rust type classification backed by declarative `defaults.toml`.

#[cfg(any(feature = "getter", feature = "builder"))]
pub(crate) mod view;

#[cfg(any(feature = "getter", feature = "builder"))]
use std::collections::BTreeSet;

use syn::{GenericArgument, Ident, PathArguments, PathSegment, Type, TypePath, TypeReference};

#[cfg(any(feature = "with", feature = "builder"))]
use crate::defaults::{AppendMethod, ContainerArity, append_method, container_arity};
use crate::defaults::{LeafClass, leaf_class};

/// Classified syntactic shape of a struct field type.
#[derive(Clone, Copy)]
pub(crate) enum FieldShape<'a> {
    Bool,
    CopyPrim,
    OwnedString,
    OwnedPath,
    /// Shared reference (`&T`) only; `&mut T` is classified as [`Self::Other`].
    Reference,
    #[cfg(any(feature = "getter", feature = "builder"))]
    Vec(&'a Type),
    Option(&'a Type),
    Other,
}

/// Recognized collection shapes for `#[bok(iter)]` and `#[bok(iter_into)]`.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone)]
pub(crate) enum CollectionShape {
    /// Single-element container such as `Vec<T>`, `BTreeSet<T>`, or
    /// `HashSet<T>`.
    Sequence(Box<Type>),
    /// Key-value map such as `BTreeMap<K, V>` or `HashMap<K, V>`.
    Map { key: Box<Type>, val: Box<Type> },
}

/// Classifies `ty` into a single [`FieldShape`] using built-in defaults.
#[cfg(any(
    feature = "with",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) fn classify(ty: &Type) -> FieldShape<'_> {
    classify_inner(ty, None)
}

/// Classifies `ty`, treating any type name in `extra_copy` as
/// [`FieldShape::CopyPrim`].
#[cfg(any(feature = "getter", feature = "builder"))]
pub(crate) fn classify_with_copy<'a>(
    ty: &'a Type,
    extra_copy: &BTreeSet<String>,
) -> FieldShape<'a> {
    classify_inner(ty, Some(extra_copy))
}

#[cfg(any(feature = "getter", feature = "builder"))]
fn vec_field_shape(ty: &Type) -> Option<FieldShape<'_>> {
    single_type_arg(ty, "Vec").map(FieldShape::Vec)
}

#[cfg(not(any(feature = "getter", feature = "builder")))]
const fn vec_field_shape(_ty: &Type) -> Option<FieldShape<'_>> {
    None
}

fn classify_inner<'a>(
    ty: &'a Type,
    #[cfg(any(feature = "getter", feature = "builder"))] extra_copy: Option<&BTreeSet<String>>,
    #[cfg(not(any(feature = "getter", feature = "builder")))] extra_copy: Option<&()>,
) -> FieldShape<'a> {
    if matches!(
        ty,
        Type::Reference(TypeReference {
            mutability: None,
            and_token: _,
            lifetime: _,
            elem: _,
            attrs: _,
        })
    ) {
        FieldShape::Reference
    } else if let Some(inner) = single_type_arg(ty, "Option") {
        FieldShape::Option(inner)
    } else if let Some(shape) = vec_field_shape(ty) {
        shape
    } else {
        last_segment_name(ty).map_or(FieldShape::Other, |ident| {
            let name = ident.to_string();
            match leaf_class(&name) {
                Some(LeafClass::Bool) => FieldShape::Bool,
                Some(LeafClass::CopyPrim) => FieldShape::CopyPrim,
                Some(LeafClass::OwnedString) => FieldShape::OwnedString,
                Some(LeafClass::OwnedPath) => FieldShape::OwnedPath,
                None => {
                    #[cfg(any(feature = "getter", feature = "builder"))]
                    if extra_copy.is_some_and(|set| set.contains(&name)) {
                        return FieldShape::CopyPrim;
                    }
                    let _ = extra_copy;
                    FieldShape::Other
                }
            }
        })
    }
}

/// Unwraps `Option<T>` into its inner `T`.
#[cfg(any(
    feature = "with",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) fn option_inner(ty: &Type) -> Option<&Type> {
    match classify(ty) {
        FieldShape::Option(inner) => Some(inner),
        #[cfg(any(feature = "getter", feature = "builder"))]
        FieldShape::Vec(_) => None,
        FieldShape::Bool
        | FieldShape::CopyPrim
        | FieldShape::OwnedString
        | FieldShape::OwnedPath
        | FieldShape::Reference
        | FieldShape::Other => None,
    }
}

/// Returns `true` when `ty` defaults to `impl Into<T>` in setters.
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) fn is_default_into(ty: &Type) -> bool {
    matches!(
        classify(ty),
        FieldShape::OwnedString | FieldShape::OwnedPath
    )
}

/// Returns `true` when `ty` is syntactically a `Result<...>` path.
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) fn is_result_path(ty: &Type) -> bool {
    last_segment(ty).is_some_and(|seg| seg.ident == "Result")
}

/// Returns `true` when `ty` owns heap memory and cannot be dropped in `const
/// fn`.
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) fn is_known_heap_owned(ty: &Type) -> bool {
    match classify(ty) {
        FieldShape::OwnedString | FieldShape::OwnedPath => true,
        #[cfg(any(feature = "getter", feature = "builder"))]
        FieldShape::Vec(_) => true,
        FieldShape::Option(inner) => is_known_heap_owned(inner),
        FieldShape::Bool | FieldShape::CopyPrim | FieldShape::Reference | FieldShape::Other => {
            collection_shape(ty).is_some()
                || last_segment(ty).is_some_and(|seg| seg.ident == "Box" || seg.ident == "Cow")
        }
    }
}

/// Extracts the element or key-value types for collections listed in
/// `defaults.toml`.
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) fn collection_shape(ty: &Type) -> Option<CollectionShape> {
    let segment = last_segment(ty)?;
    let name = segment.ident.to_string();
    let arity = container_arity(&name)?;
    let mut types = type_args(segment);
    match arity {
        ContainerArity::Sequence => {
            Some(CollectionShape::Sequence(Box::new(types.next()?.clone())))
        }
        ContainerArity::Map => Some(CollectionShape::Map {
            key: Box::new(types.next()?.clone()),
            val: Box::new(types.next()?.clone()),
        }),
    }
}

/// Extracts the append method and element types for collections listed in
/// `defaults.toml`.
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) fn collection_append(ty: &Type) -> Option<(AppendMethod, CollectionShape)> {
    let segment = last_segment(ty)?;
    let name = segment.ident.to_string();
    let method = append_method(&name)?;
    let shape = collection_shape(ty)?;
    Some((method, shape))
}

/// Strips surrounding transparent `Type::Group` and `Type::Paren` wrappers.
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) fn peel_parens(ty: &Type) -> &Type {
    match ty {
        Type::Group(group) => peel_parens(&group.elem),
        Type::Paren(paren) => peel_parens(&paren.elem),
        Type::Array(_)
        | Type::FnPtr(_)
        | Type::ImplTrait(_)
        | Type::Infer(_)
        | Type::Macro(_)
        | Type::Never(_)
        | Type::Path(_)
        | Type::Ptr(_)
        | Type::Reference(_)
        | Type::Slice(_)
        | Type::TraitObject(_)
        | Type::Tuple(_)
        | Type::Verbatim(_)
        | _ => ty,
    }
}

/// Yields generic type arguments from an angle-bracketed path segment.
pub(crate) fn type_args(segment: &PathSegment) -> impl Iterator<Item = &Type> {
    let args = match &segment.arguments {
        PathArguments::AngleBracketed(args) => Some(args.args.iter()),
        PathArguments::None | PathArguments::Parenthesized(_) => None,
    };
    args.into_iter().flatten().filter_map(|arg| match arg {
        GenericArgument::Type(inner) => Some(inner),
        GenericArgument::Lifetime(_)
        | GenericArgument::Const(_)
        | GenericArgument::AssocType(_)
        | GenericArgument::AssocConst(_)
        | GenericArgument::Constraint(_)
        | _ => None,
    })
}

fn single_type_arg<'a>(ty: &'a Type, expected_ident: &str) -> Option<&'a Type> {
    let segment = last_segment(ty)?;
    if segment.ident != expected_ident {
        return None;
    }
    let mut types = type_args(segment);
    let first = types.next()?;
    types.next().is_none().then_some(first)
}

fn last_segment(ty: &Type) -> Option<&PathSegment> {
    let Type::Path(TypePath {
        qself: None,
        path,
        attrs: _,
    }) = ty
    else {
        return None;
    };
    path.segments.last()
}

fn last_segment_name(ty: &Type) -> Option<&Ident> {
    let segment = last_segment(ty)?;
    matches!(segment.arguments, PathArguments::None).then_some(&segment.ident)
}
