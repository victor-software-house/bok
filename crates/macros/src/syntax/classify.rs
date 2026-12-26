//! Syntactic Rust type classification backed by declarative `defaults.toml`.

use syn::{GenericArgument, Ident, PathArguments, PathSegment, Type, TypePath, TypeReference};

#[cfg(any(feature = "with", feature = "builder"))]
use crate::defaults::ContainerArity;
use crate::defaults::{LeafClass, MacroDefaults};

/// Classified syntactic shape of a struct field type.
#[derive(Clone, Copy)]
pub(crate) enum FieldShape<'a> {
    Bool,
    CopyPrim,
    OwnedString,
    OwnedPath,
    /// Shared reference (`&T`) only; `&mut T` is classified as [`Self::Other`].
    Reference,
    #[cfg(feature = "getters")]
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

/// Classifies `ty` into a single [`FieldShape`] using
/// `src/assets/defaults.toml`.
pub(crate) fn classify(ty: &Type) -> FieldShape<'_> {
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
        return FieldShape::Reference;
    }
    if let Some(inner) = single_type_arg(ty, "Option") {
        return FieldShape::Option(inner);
    }
    #[cfg(feature = "getters")]
    if let Some(elem) = single_type_arg(ty, "Vec") {
        return FieldShape::Vec(elem);
    }
    match last_segment_name(ty).and_then(lookup_leaf) {
        Some(LeafClass::Bool) => FieldShape::Bool,
        Some(LeafClass::CopyPrim) => FieldShape::CopyPrim,
        Some(LeafClass::OwnedString) => FieldShape::OwnedString,
        Some(LeafClass::OwnedPath) => FieldShape::OwnedPath,
        None => FieldShape::Other,
    }
}

/// Unwraps `Option<T>` into its inner `T`.
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) fn option_inner(ty: &Type) -> Option<&Type> {
    match classify(ty) {
        FieldShape::Option(inner) => Some(inner),
        #[cfg(feature = "getters")]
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

/// Extracts the element or key-value types for collections listed in
/// `defaults.toml`.
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) fn collection_shape(ty: &Type) -> Option<CollectionShape> {
    let segment = last_segment(ty)?;
    let name = segment.ident.to_string();
    let arity = MacroDefaults::get().container_arity(&name)?;
    let PathArguments::AngleBracketed(args) = &segment.arguments else {
        return None;
    };
    let mut types = args.args.iter().filter_map(|arg| match arg {
        GenericArgument::Type(inner) => Some(inner),
        GenericArgument::Lifetime(_)
        | GenericArgument::Const(_)
        | GenericArgument::AssocType(_)
        | GenericArgument::AssocConst(_)
        | GenericArgument::Constraint(_)
        | _ => None,
    });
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

fn lookup_leaf(ident: &Ident) -> Option<LeafClass> {
    MacroDefaults::get().leaf_class(&ident.to_string())
}

fn single_type_arg<'a>(ty: &'a Type, expected_ident: &str) -> Option<&'a Type> {
    let segment = last_segment(ty)?;
    if segment.ident != expected_ident {
        return None;
    }
    let PathArguments::AngleBracketed(args) = &segment.arguments else {
        return None;
    };
    let mut types = args.args.iter().filter_map(|arg| match arg {
        GenericArgument::Type(inner) => Some(inner),
        GenericArgument::Lifetime(_)
        | GenericArgument::Const(_)
        | GenericArgument::AssocType(_)
        | GenericArgument::AssocConst(_)
        | GenericArgument::Constraint(_)
        | _ => None,
    });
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
