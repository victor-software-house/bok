//! Inline struct and array-of-tables emission for `#[derive(Defaults)]`.

use proc_macro2::{Literal, Span, TokenStream};
use quote::quote;
use syn::{
    Error, Ident, Path, PathArguments, PathSegment, Result, Token, Type, TypeArray, TypePath,
    TypeReference, parse_str,
};

use super::InlineMode;
use super::emit::{ConstMode, emit_typed_expr, require_runtime};
use super::emit_scalar::{expect_seq, type_mismatch, unsupported_field};
use super::node::ConfigNode;
use crate::classify::type_args;

/// Emits a `#[bok(inline)]` struct, slice/Vec/array of structs, Option, or map.
pub(super) fn emit_inline_field(
    node: &ConfigNode,
    ty: &Type,
    field_name: &str,
    mode: ConstMode,
    inline_mode: InlineMode,
    crate_path: &Path,
    span: Span,
) -> Result<TokenStream> {
    if inline_mode == InlineMode::WithDefault && mode == ConstMode::Const {
        return Err(Error::new(
            span,
            "`#[bok(inline(default))]` cannot be used with `#[bok(const_defaults)]`",
        ));
    }
    match ty {
        Type::Reference(TypeReference {
            elem,
            mutability: None,
            and_token: _,
            lifetime: _,
            attrs: _,
        }) => {
            if let Type::Slice(slice) = elem.as_ref() {
                let items = expect_seq(node, "&[T]", field_name, span)?;
                let mut rendered = Vec::with_capacity(items.len());
                for entry in items {
                    rendered.push(emit_struct_literal(
                        entry,
                        &slice.elem,
                        field_name,
                        mode,
                        inline_mode,
                        span,
                    )?);
                }
                return Ok(quote! { &[#(#rendered),*] });
            }
            Err(unsupported_field(ty, field_name, span))
        }
        Type::Array(TypeArray {
            elem,
            len: _,
            bracket_token: _,
            semi_token: _,
            attrs: _,
        }) => {
            let items = expect_seq(node, "[T; N]", field_name, span)?;
            let mut rendered = Vec::with_capacity(items.len());
            for entry in items {
                rendered.push(emit_struct_literal(
                    entry,
                    elem,
                    field_name,
                    mode,
                    inline_mode,
                    span,
                )?);
            }
            Ok(quote! { [#(#rendered),*] })
        }
        Type::Path(TypePath {
            qself: None,
            path,
            attrs: _,
        }) => {
            let Some(segment) = path.segments.last() else {
                return Err(unsupported_field(ty, field_name, span));
            };
            emit_inline_path(
                node,
                ty,
                segment,
                field_name,
                mode,
                inline_mode,
                crate_path,
                span,
            )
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

#[expect(
    clippy::too_many_arguments,
    reason = "internal dispatcher for inline path shapes in Defaults"
)]
fn emit_inline_path(
    node: &ConfigNode,
    full_ty: &Type,
    segment: &PathSegment,
    field_name: &str,
    mode: ConstMode,
    inline_mode: InlineMode,
    crate_path: &Path,
    span: Span,
) -> Result<TokenStream> {
    let name = segment.ident.to_string();
    match name.as_str() {
        "Option" => {
            if matches!(node, ConfigNode::Null) {
                return Ok(quote! { ::core::option::Option::None });
            }
            let Some(inner) = type_args(segment).next() else {
                return Err(unsupported_field(full_ty, field_name, span));
            };
            let expr = emit_struct_literal(node, inner, field_name, mode, inline_mode, span)?;
            Ok(quote! { ::core::option::Option::Some(#expr) })
        }
        "Vec" | "VecDeque" | "BTreeSet" | "HashSet" => {
            require_runtime(mode, &name, field_name, span)?;
            let Some(elem) = type_args(segment).next() else {
                return Err(unsupported_field(full_ty, field_name, span));
            };
            let items = expect_seq(node, &format!("{name}<T>"), field_name, span)?;
            let mut rendered = Vec::with_capacity(items.len());
            for entry in items {
                rendered.push(emit_struct_literal(
                    entry,
                    elem,
                    field_name,
                    mode,
                    inline_mode,
                    span,
                )?);
            }
            Ok(match name.as_str() {
                "Vec" => quote! { #crate_path::__private::alloc::vec![#(#rendered),*] },
                "VecDeque" => quote! {
                    #crate_path::__private::alloc::collections::VecDeque::from([#(#rendered),*])
                },
                "BTreeSet" => quote! {
                    #crate_path::__private::alloc::collections::BTreeSet::from([#(#rendered),*])
                },
                _ => quote! {
                    #crate_path::__private::std::collections::HashSet::from([#(#rendered),*])
                },
            })
        }
        "BTreeMap" | "HashMap" => {
            require_runtime(mode, &name, field_name, span)?;
            let mut args = type_args(segment);
            let (Some(key_ty), Some(val_ty)) = (args.next(), args.next()) else {
                return Err(unsupported_field(full_ty, field_name, span));
            };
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
                let key_expr = emit_typed_expr(
                    &ConfigNode::Str(key.clone()),
                    key_ty,
                    field_name,
                    mode,
                    crate_path,
                    span,
                )?;
                let val_expr =
                    emit_struct_literal(val, val_ty, field_name, mode, inline_mode, span)?;
                pairs.push(quote! { (#key_expr, #val_expr) });
            }
            Ok(if name == "BTreeMap" {
                quote! { #crate_path::__private::alloc::collections::BTreeMap::from([#(#pairs),*]) }
            } else {
                quote! { #crate_path::__private::std::collections::HashMap::from([#(#pairs),*]) }
            })
        }
        _ => emit_struct_literal(node, full_ty, field_name, mode, inline_mode, span),
    }
}

fn emit_struct_literal(
    node: &ConfigNode,
    struct_ty: &Type,
    field_name: &str,
    mode: ConstMode,
    inline_mode: InlineMode,
    span: Span,
) -> Result<TokenStream> {
    let Some(map) = node.as_map() else {
        return Err(type_mismatch("table/struct", node, field_name, span));
    };
    let mut fields = Vec::with_capacity(map.len());
    for (key, val) in map {
        let ident = key_to_field_ident(key, span)?;
        let val_expr = emit_inferred_expr(val, mode, span)?;
        fields.push(quote! { #ident: #val_expr });
    }
    let tail = match inline_mode {
        InlineMode::Strict => TokenStream::new(),
        InlineMode::WithDefault => quote! { ..::core::default::Default::default() },
    };
    let mut expr_ty = struct_ty.clone();
    if let Type::Path(tp) = &mut expr_ty {
        for seg in &mut tp.path.segments {
            if let PathArguments::AngleBracketed(args) = &mut seg.arguments {
                args.colon2_token = Some(Token![::](span));
            }
        }
    }
    Ok(quote! {
        #expr_ty {
            #(#fields,)*
            #tail
        }
    })
}

fn key_to_field_ident(key: &str, span: Span) -> Result<Ident> {
    if parse_str::<Ident>(key).is_ok() {
        return Ok(Ident::new(key, span));
    }
    if parse_str::<Ident>(&format!("r#{key}")).is_ok() {
        return Ok(Ident::new_raw(key, span));
    }
    Err(Error::new(
        span,
        format!("inline table key `{key}` is not a valid Rust field identifier"),
    ))
}

fn emit_inferred_expr(node: &ConfigNode, mode: ConstMode, span: Span) -> Result<TokenStream> {
    match node {
        ConfigNode::Bool(flag) => Ok(quote! { #flag }),
        ConfigNode::Int(val) => {
            let lit = Literal::i128_unsuffixed(*val);
            Ok(quote! { #lit })
        }
        ConfigNode::Float(val) => {
            let lit = Literal::f64_unsuffixed(*val);
            Ok(quote! { #lit })
        }
        ConfigNode::Str(text) => match mode {
            ConstMode::Const => Ok(quote! { #text }),
            ConstMode::Runtime => Ok(quote! { ::core::convert::Into::into(#text) }),
        },
        ConfigNode::Null => Ok(quote! { ::core::option::Option::None }),
        ConfigNode::Seq(items) => {
            let mut rendered = Vec::with_capacity(items.len());
            for item in items {
                rendered.push(emit_inferred_expr(item, mode, span)?);
            }
            match mode {
                ConstMode::Const => Ok(quote! { [#(#rendered),*] }),
                ConstMode::Runtime => Ok(quote! { ::core::convert::Into::into([#(#rendered),*]) }),
            }
        }
        ConfigNode::Map(_) => Err(Error::new(
            span,
            "nested tables inside `#[bok(inline)]` require their own `#[derive(Defaults)]` or explicit `#[bok(nested)]` field",
        )),
    }
}
