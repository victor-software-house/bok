//! Emit typed Rust expressions from parsed config nodes.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{Error, Expr, Lit, Path, PathSegment, Result, Type, TypeArray, TypePath, TypeReference};

use super::emit_scalar::{
    emit_char, emit_duration, emit_float, emit_int, emit_net_addr, emit_non_zero, expect_seq,
    expect_str, type_mismatch, unsupported_field,
};
use super::node::ConfigNode;
use crate::classify::type_args;

/// Whether the emitted initializer must be valid in a `const` context.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConstMode {
    Runtime,
    Const,
}

/// Emits a typed Rust expression for `node` matching `ty`.
pub(crate) fn emit_typed_expr(
    node: &ConfigNode,
    ty: &Type,
    field_name: &str,
    mode: ConstMode,
    crate_path: &Path,
    span: Span,
) -> Result<TokenStream> {
    match ty {
        Type::Reference(TypeReference {
            elem,
            mutability: None,
            and_token: _,
            lifetime: _,
            attrs: _,
        }) => emit_ref(node, elem, field_name, mode, crate_path, span),
        Type::Array(TypeArray {
            elem,
            len,
            bracket_token: _,
            semi_token: _,
            attrs: _,
        }) => emit_array(node, elem, len, field_name, mode, crate_path, span),
        Type::Path(TypePath {
            qself: None,
            path,
            attrs: _,
        }) => {
            let Some(segment) = path.segments.last() else {
                return Err(unsupported_field(ty, field_name, span));
            };
            emit_path_expr(node, ty, segment, field_name, mode, crate_path, span)
        }
        Type::Reference(_)
        | Type::Path(_)
        | Type::Group(_)
        | Type::ImplTrait(_)
        | Type::Infer(_)
        | Type::Macro(_)
        | Type::Never(_)
        | Type::Paren(_)
        | Type::Ptr(_)
        | Type::Slice(_)
        | Type::TraitObject(_)
        | Type::Tuple(_)
        | Type::Verbatim(_)
        | _ => Err(unsupported_field(ty, field_name, span)),
    }
}

fn emit_ref(
    node: &ConfigNode,
    elem: &Type,
    field_name: &str,
    mode: ConstMode,
    crate_path: &Path,
    span: Span,
) -> Result<TokenStream> {
    if let Type::Path(TypePath {
        qself: None,
        path,
        attrs: _,
    }) = elem
        && path
            .segments
            .last()
            .is_some_and(|seg| seg.ident == "str" && seg.arguments.is_none())
    {
        let text = expect_str(node, "&str", field_name, span)?;
        return Ok(quote! { #text });
    }
    if let Type::Slice(slice) = elem {
        let items = expect_seq(node, "&[T]", field_name, span)?;
        let mut rendered = Vec::with_capacity(items.len());
        for entry in items {
            rendered.push(emit_typed_expr(
                entry,
                &slice.elem,
                field_name,
                mode,
                crate_path,
                span,
            )?);
        }
        return Ok(quote! { &[#(#rendered),*] });
    }
    Err(unsupported_field(elem, field_name, span))
}

fn emit_array(
    node: &ConfigNode,
    elem: &Type,
    len_expr: &Expr,
    field_name: &str,
    mode: ConstMode,
    crate_path: &Path,
    span: Span,
) -> Result<TokenStream> {
    let items = expect_seq(node, "[T; N]", field_name, span)?;
    if let Expr::Lit(expr_lit) = len_expr
        && let Lit::Int(lit_int) = &expr_lit.lit
        && let Ok(expected_len) = lit_int.base10_parse::<usize>()
        && items.len() != expected_len
    {
        return Err(Error::new(
            span,
            format!(
                "field `{field_name}` expects an array of length {expected_len}, found {}",
                items.len()
            ),
        ));
    }
    let mut rendered = Vec::with_capacity(items.len());
    for entry in items {
        rendered.push(emit_typed_expr(
            entry, elem, field_name, mode, crate_path, span,
        )?);
    }
    Ok(quote! { [#(#rendered),*] })
}

fn emit_path_expr(
    node: &ConfigNode,
    full_ty: &Type,
    segment: &PathSegment,
    field_name: &str,
    mode: ConstMode,
    crate_path: &Path,
    span: Span,
) -> Result<TokenStream> {
    let name = segment.ident.to_string();
    match name.as_str() {
        "bool" => {
            let ConfigNode::Bool(flag) = node else {
                return Err(type_mismatch("bool", node, field_name, span));
            };
            Ok(quote! { #flag })
        }
        "char" => emit_char(node, field_name, span),
        "u8" | "u16" | "u32" | "u64" | "u128" | "usize" | "i8" | "i16" | "i32" | "i64" | "i128"
        | "isize" => emit_int(node, &name, field_name, span),
        "f32" | "f64" => emit_float(node, &name, field_name, span),
        "NonZero" | "NonZeroU8" | "NonZeroU16" | "NonZeroU32" | "NonZeroU64" | "NonZeroU128"
        | "NonZeroUsize" | "NonZeroI8" | "NonZeroI16" | "NonZeroI32" | "NonZeroI64"
        | "NonZeroI128" | "NonZeroIsize" => {
            emit_non_zero(node, full_ty, &name, segment, field_name, span)
        }
        "Duration" => emit_duration(node, field_name, span),
        "IpAddr" | "Ipv4Addr" | "Ipv6Addr" | "SocketAddr" | "SocketAddrV4" | "SocketAddrV6" => {
            emit_net_addr(node, &name, field_name, span)
        }
        "String" => {
            require_runtime(mode, "String", field_name, span)?;
            let text = expect_str(node, "String", field_name, span)?;
            Ok(quote! { #crate_path::__private::alloc::string::String::from(#text) })
        }
        "PathBuf" => {
            require_runtime(mode, "PathBuf", field_name, span)?;
            let text = expect_str(node, "PathBuf", field_name, span)?;
            Ok(quote! { #crate_path::__private::std::path::PathBuf::from(#text) })
        }
        "Cow" => emit_cow(node, full_ty, segment, field_name, mode, crate_path, span),
        "Option" => emit_option(node, segment, field_name, mode, crate_path, span),
        "Vec" | "VecDeque" | "LinkedList" | "BinaryHeap" | "BTreeSet" | "HashSet" => emit_sequence(
            node, full_ty, segment, &name, field_name, mode, crate_path, span,
        ),
        "Box" => emit_box(node, full_ty, segment, field_name, mode, crate_path, span),
        "BTreeMap" | "HashMap" => emit_map(
            node, full_ty, segment, &name, field_name, mode, crate_path, span,
        ),
        _ => Err(unsupported_field(full_ty, field_name, span)),
    }
}

fn emit_cow(
    node: &ConfigNode,
    full_ty: &Type,
    segment: &PathSegment,
    field_name: &str,
    mode: ConstMode,
    crate_path: &Path,
    span: Span,
) -> Result<TokenStream> {
    let Some(inner) = type_args(segment).next() else {
        return Err(unsupported_field(full_ty, field_name, span));
    };
    if let Type::Path(TypePath {
        qself: None,
        path,
        attrs: _,
    }) = inner
        && path.is_ident("str")
    {
        let text = expect_str(node, "Cow<'static, str>", field_name, span)?;
        return Ok(quote! { #crate_path::__private::alloc::borrow::Cow::Borrowed(#text) });
    }
    if let Type::Slice(slice) = inner {
        let items = expect_seq(node, "Cow<'static, [T]>", field_name, span)?;
        let mut rendered = Vec::with_capacity(items.len());
        for entry in items {
            rendered.push(emit_typed_expr(
                entry,
                &slice.elem,
                field_name,
                mode,
                crate_path,
                span,
            )?);
        }
        return Ok(quote! {
            #crate_path::__private::alloc::borrow::Cow::Borrowed(&[#(#rendered),*])
        });
    }
    Err(unsupported_field(full_ty, field_name, span))
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal collection emitter matching sequence containers"
)]
fn emit_sequence(
    node: &ConfigNode,
    full_ty: &Type,
    segment: &PathSegment,
    name: &str,
    field_name: &str,
    mode: ConstMode,
    crate_path: &Path,
    span: Span,
) -> Result<TokenStream> {
    require_runtime(mode, name, field_name, span)?;
    let elem = first_type_arg(segment, full_ty, field_name, span)?;
    let items = expect_seq(node, &format!("{name}<T>"), field_name, span)?;
    let mut rendered = Vec::with_capacity(items.len());
    for entry in items {
        rendered.push(emit_typed_expr(
            entry, elem, field_name, mode, crate_path, span,
        )?);
    }
    let ctor = match name {
        "Vec" => quote! { #crate_path::__private::alloc::vec![#(#rendered),*] },
        "VecDeque" => quote! {
            #crate_path::__private::alloc::collections::VecDeque::from([#(#rendered),*])
        },
        "LinkedList" => quote! {
            #crate_path::__private::alloc::collections::LinkedList::from([#(#rendered),*])
        },
        "BinaryHeap" => quote! {
            #crate_path::__private::alloc::collections::BinaryHeap::from([#(#rendered),*])
        },
        "BTreeSet" => quote! {
            #crate_path::__private::alloc::collections::BTreeSet::from([#(#rendered),*])
        },
        "HashSet" => quote! {
            #crate_path::__private::std::collections::HashSet::from([#(#rendered),*])
        },
        _ => return Err(unsupported_field(full_ty, field_name, span)),
    };
    Ok(ctor)
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal map emitter matching BTreeMap and HashMap"
)]
fn emit_map(
    node: &ConfigNode,
    full_ty: &Type,
    segment: &PathSegment,
    name: &str,
    field_name: &str,
    mode: ConstMode,
    crate_path: &Path,
    span: Span,
) -> Result<TokenStream> {
    require_runtime(mode, name, field_name, span)?;
    let (key_ty, val_ty) = pair_type_args(segment, full_ty, field_name, span)?;
    let Some(entries) = node.as_map() else {
        return Err(type_mismatch(
            &format!("{name}<K, V>"),
            node,
            field_name,
            span,
        ));
    };
    let mut pairs = Vec::with_capacity(entries.len());
    for (key, val) in entries {
        let key_node = parse_map_key_node(key, key_ty, field_name, span)?;
        let key_expr = emit_typed_expr(&key_node, key_ty, field_name, mode, crate_path, span)?;
        let val_expr = emit_typed_expr(val, val_ty, field_name, mode, crate_path, span)?;
        pairs.push(quote! { (#key_expr, #val_expr) });
    }
    let ctor = match name {
        "BTreeMap" => quote! {
            #crate_path::__private::alloc::collections::BTreeMap::from([#(#pairs),*])
        },
        "HashMap" => quote! {
            #crate_path::__private::std::collections::HashMap::from([#(#pairs),*])
        },
        _ => return Err(unsupported_field(full_ty, field_name, span)),
    };
    Ok(ctor)
}

fn parse_map_key_node(
    raw_key: &str,
    key_ty: &Type,
    field_name: &str,
    span: Span,
) -> Result<ConfigNode> {
    let Type::Path(TypePath {
        qself: None,
        path,
        attrs: _,
    }) = key_ty
    else {
        return Ok(ConfigNode::Str(raw_key.to_owned()));
    };
    let Some(seg) = path.segments.last() else {
        return Ok(ConfigNode::Str(raw_key.to_owned()));
    };
    match seg.ident.to_string().as_str() {
        "u8" | "u16" | "u32" | "u64" | "u128" | "usize" | "i8" | "i16" | "i32" | "i64" | "i128"
        | "isize" | "NonZero" | "NonZeroU8" | "NonZeroU16" | "NonZeroU32" | "NonZeroU64"
        | "NonZeroU128" | "NonZeroUsize" | "NonZeroI8" | "NonZeroI16" | "NonZeroI32"
        | "NonZeroI64" | "NonZeroI128" | "NonZeroIsize" => {
            let parsed: i128 = raw_key.parse().map_err(|err| {
                Error::new(
                    span,
                    format!(
                        "map key `{raw_key}` for field `{field_name}` is not a valid integer: {err}"
                    ),
                )
            })?;
            Ok(ConfigNode::Int(parsed))
        }
        "bool" => match raw_key {
            "true" => Ok(ConfigNode::Bool(true)),
            "false" => Ok(ConfigNode::Bool(false)),
            _ => Err(Error::new(
                span,
                format!("map key `{raw_key}` for field `{field_name}` is not a valid bool"),
            )),
        },
        _ => Ok(ConfigNode::Str(raw_key.to_owned())),
    }
}

fn emit_option(
    node: &ConfigNode,
    segment: &PathSegment,
    field_name: &str,
    mode: ConstMode,
    crate_path: &Path,
    span: Span,
) -> Result<TokenStream> {
    if matches!(node, ConfigNode::Null) {
        return Ok(quote! { ::core::option::Option::None });
    }
    let Some(inner) = type_args(segment).next() else {
        return Err(Error::new(
            span,
            format!("field `{field_name}` has an invalid `Option` type"),
        ));
    };
    let expr = emit_typed_expr(node, inner, field_name, mode, crate_path, span)?;
    Ok(quote! { ::core::option::Option::Some(#expr) })
}

fn first_type_arg<'a>(
    segment: &'a PathSegment,
    full_ty: &Type,
    field_name: &str,
    span: Span,
) -> Result<&'a Type> {
    type_args(segment)
        .next()
        .ok_or_else(|| unsupported_field(full_ty, field_name, span))
}

fn pair_type_args<'a>(
    segment: &'a PathSegment,
    full_ty: &Type,
    field_name: &str,
    span: Span,
) -> Result<(&'a Type, &'a Type)> {
    let mut iter = type_args(segment);
    let first = iter
        .next()
        .ok_or_else(|| unsupported_field(full_ty, field_name, span))?;
    let second = iter
        .next()
        .ok_or_else(|| unsupported_field(full_ty, field_name, span))?;
    Ok((first, second))
}

pub(super) fn require_runtime(
    mode: ConstMode,
    ty_name: &str,
    field_name: &str,
    span: Span,
) -> Result<()> {
    if mode == ConstMode::Const {
        return Err(Error::new(
            span,
            format!(
                "field `{field_name}` of type `{ty_name}` cannot be emitted in `#[bok(const_defaults)]`; use `&'static str`/`&'static [T]` or drop `const_defaults`"
            ),
        ));
    }
    Ok(())
}

fn emit_box(
    node: &ConfigNode,
    full_ty: &Type,
    segment: &PathSegment,
    field_name: &str,
    mode: ConstMode,
    crate_path: &Path,
    span: Span,
) -> Result<TokenStream> {
    require_runtime(mode, "Box", field_name, span)?;
    let inner = first_type_arg(segment, full_ty, field_name, span)?;
    if let Type::Path(TypePath {
        qself: None,
        path,
        attrs: _,
    }) = inner
        && path.is_ident("str")
    {
        let text = expect_str(node, "Box<str>", field_name, span)?;
        return Ok(quote! { #crate_path::__private::alloc::boxed::Box::<str>::from(#text) });
    }
    if let Type::Slice(slice) = inner {
        let items = expect_seq(node, "Box<[T]>", field_name, span)?;
        let mut rendered = Vec::with_capacity(items.len());
        for entry in items {
            rendered.push(emit_typed_expr(
                entry,
                &slice.elem,
                field_name,
                mode,
                crate_path,
                span,
            )?);
        }
        return Ok(quote! {
            #crate_path::__private::alloc::boxed::Box::from([#(#rendered),*])
        });
    }
    let expr = emit_typed_expr(node, inner, field_name, mode, crate_path, span)?;
    Ok(quote! { #crate_path::__private::alloc::boxed::Box::new(#expr) })
}
