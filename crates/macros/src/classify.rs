//! Syntactic Rust type classification for `bok` field defaults.
//!
//! Procedural macros inspect the written AST without type resolution, so every
//! default inferred here can be overridden explicitly via `#[bok(...)]`.

use syn::{GenericArgument, Ident, PathArguments, PathSegment, Type, TypePath};

/// Recognized collection shapes for `#[bok(iter)]` and `#[bok(iter_into)]`.
#[derive(Clone)]
pub(crate) enum CollectionShape<'a> {
    /// Single-element container such as `Vec<T>`, `BTreeSet<T>`, `HashSet<T>`,
    /// or `IndexSet<T>`.
    Sequence(&'a Type),
    /// Key-value map such as `BTreeMap<K, V>`, `HashMap<K, V>`, or
    /// `IndexMap<K, V>`.
    Map { key: &'a Type, val: &'a Type },
}

/// Returns `true` when `ty` is syntactically `bool` or `core::primitive::bool`.
pub(crate) fn is_bool(ty: &Type) -> bool {
    last_segment_name(ty).is_some_and(|ident| ident == "bool")
}

/// Returns `true` when `ty` is an owned string or path that defaults to
/// `impl Into<T>` unless `#[bok(exact)]` is set.
pub(crate) fn is_default_into(ty: &Type) -> bool {
    last_segment_name(ty).is_some_and(|ident| ident == "String" || ident == "PathBuf")
}

/// Unwraps `Option<T>` / `core::option::Option<T>` / `std::option::Option<T>`
/// into its inner `T`.
pub(crate) fn option_inner(ty: &Type) -> Option<&Type> {
    let segment = last_segment(ty)?;
    if segment.ident != "Option" {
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

/// Extracts the element or key-value types for common standard collections.
pub(crate) fn collection_shape(ty: &Type) -> Option<CollectionShape<'_>> {
    let segment = last_segment(ty)?;
    let name = segment.ident.to_string();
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
    match name.as_str() {
        "Vec" | "VecDeque" | "LinkedList" | "BinaryHeap" | "BTreeSet" | "HashSet" | "IndexSet" => {
            let elem = types.next()?;
            Some(CollectionShape::Sequence(elem))
        }
        "BTreeMap" | "HashMap" | "IndexMap" => {
            let key = types.next()?;
            let val = types.next()?;
            Some(CollectionShape::Map { key, val })
        }
        _ => None,
    }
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
