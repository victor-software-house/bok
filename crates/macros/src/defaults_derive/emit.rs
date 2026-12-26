//! Emit typed Rust expressions from parsed config nodes.

use proc_macro2::{Literal, Span, TokenStream};
use quote::quote;
use syn::spanned::Spanned;
use syn::{
    Error, Expr, GenericArgument, Lit, PathArguments, PathSegment, Result, Type, TypeArray,
    TypePath, TypeReference,
};

use super::node::ConfigNode;
use crate::defaults::MacroDefaults;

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
    span: Span,
) -> Result<TokenStream> {
    match ty {
        Type::Reference(TypeReference {
            elem,
            mutability: None,
            and_token: _,
            lifetime: _,
            attrs: _,
        }) => emit_ref(node, elem, field_name, mode, span),
        Type::Array(TypeArray {
            elem,
            len,
            bracket_token: _,
            semi_token: _,
            attrs: _,
        }) => emit_array(node, elem, len, field_name, mode, span),
        Type::Path(TypePath {
            qself: None,
            path,
            attrs: _,
        }) => {
            let Some(segment) = path.segments.last() else {
                return Err(unsupported_field(ty, field_name, span));
            };
            emit_path_expr(node, ty, segment, field_name, mode, span)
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
    span: Span,
) -> Result<TokenStream> {
    if let Type::Path(TypePath {
        qself: None,
        path,
        attrs: _,
    }) = elem
        && path.is_ident("str")
    {
        let text = expect_str(node, "&str", field_name, span)?;
        return Ok(quote! { #text });
    }
    if let Type::Slice(slice) = elem {
        let items = expect_seq(node, "&[T]", field_name, span)?;
        let mut rendered = Vec::with_capacity(items.len());
        for entry in items {
            rendered.push(emit_typed_expr(entry, &slice.elem, field_name, mode, span)?);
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
        rendered.push(emit_typed_expr(entry, elem, field_name, mode, span)?);
    }
    Ok(quote! { [#(#rendered),*] })
}

fn emit_path_expr(
    node: &ConfigNode,
    full_ty: &Type,
    segment: &PathSegment,
    field_name: &str,
    mode: ConstMode,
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
        "char" => {
            let text = expect_str(node, "char", field_name, span)?;
            let mut chars = text.chars();
            let Some(ch) = chars.next() else {
                return Err(Error::new(
                    span,
                    format!("field `{field_name}` expects a single character, found empty string"),
                ));
            };
            if chars.next().is_some() {
                return Err(Error::new(
                    span,
                    format!("field `{field_name}` expects a single character, found `{text}`"),
                ));
            }
            Ok(quote! { #ch })
        }
        "u8" | "u16" | "u32" | "u64" | "u128" | "usize" | "i8" | "i16" | "i32" | "i64" | "i128"
        | "isize" => emit_int(node, &name, field_name, span),
        "f32" | "f64" => emit_float(node, &name, field_name, span),
        "NonZeroU8" | "NonZeroU16" | "NonZeroU32" | "NonZeroU64" | "NonZeroU128"
        | "NonZeroUsize" | "NonZeroI8" | "NonZeroI16" | "NonZeroI32" | "NonZeroI64"
        | "NonZeroI128" | "NonZeroIsize" => emit_non_zero(node, full_ty, &name, field_name, span),
        "Duration" => emit_duration(node, field_name, span),
        "String" => {
            require_runtime(mode, "String", field_name, span)?;
            let text = expect_str(node, "String", field_name, span)?;
            Ok(quote! { ::std::string::String::from(#text) })
        }
        "PathBuf" => {
            require_runtime(mode, "PathBuf", field_name, span)?;
            let text = expect_str(node, "PathBuf", field_name, span)?;
            Ok(quote! { ::std::path::PathBuf::from(#text) })
        }
        "Cow" => {
            let text = expect_str(node, "Cow<'static, str>", field_name, span)?;
            Ok(quote! { ::std::borrow::Cow::Borrowed(#text) })
        }
        "Option" => emit_option(node, segment, field_name, mode, span),
        "Vec" => {
            require_runtime(mode, "Vec", field_name, span)?;
            let elem = first_type_arg(segment, full_ty, field_name, span)?;
            let items = expect_seq(node, "Vec<T>", field_name, span)?;
            let mut rendered = Vec::with_capacity(items.len());
            for entry in items {
                rendered.push(emit_typed_expr(entry, elem, field_name, mode, span)?);
            }
            Ok(quote! { ::std::vec![#(#rendered),*] })
        }
        "BTreeSet" => {
            require_runtime(mode, "BTreeSet", field_name, span)?;
            let elem = first_type_arg(segment, full_ty, field_name, span)?;
            let items = expect_seq(node, "BTreeSet<T>", field_name, span)?;
            let mut rendered = Vec::with_capacity(items.len());
            for entry in items {
                rendered.push(emit_typed_expr(entry, elem, field_name, mode, span)?);
            }
            Ok(quote! { ::std::collections::BTreeSet::from([#(#rendered),*]) })
        }
        "BTreeMap" => {
            require_runtime(mode, "BTreeMap", field_name, span)?;
            let (key_ty, val_ty) = pair_type_args(segment, full_ty, field_name, span)?;
            let Some(entries) = node.as_map() else {
                return Err(type_mismatch("BTreeMap<K, V>", node, field_name, span));
            };
            let mut pairs = Vec::with_capacity(entries.len());
            for (key, val) in entries {
                let key_expr = emit_typed_expr(
                    &ConfigNode::Str(key.clone()),
                    key_ty,
                    field_name,
                    mode,
                    span,
                )?;
                let val_expr = emit_typed_expr(val, val_ty, field_name, mode, span)?;
                pairs.push(quote! { (#key_expr, #val_expr) });
            }
            Ok(quote! { ::std::collections::BTreeMap::from([#(#pairs),*]) })
        }
        _ => Err(unsupported_field(full_ty, field_name, span)),
    }
}

fn emit_option(
    node: &ConfigNode,
    segment: &PathSegment,
    field_name: &str,
    mode: ConstMode,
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
    let expr = emit_typed_expr(node, inner, field_name, mode, span)?;
    Ok(quote! { ::core::option::Option::Some(#expr) })
}

fn emit_int(node: &ConfigNode, ty_name: &str, field_name: &str, span: Span) -> Result<TokenStream> {
    let ConfigNode::Int(num) = *node else {
        return Err(type_mismatch(ty_name, node, field_name, span));
    };
    let lit = match ty_name {
        "u8" => u8::try_from(num).map(Literal::u8_suffixed).ok(),
        "u16" => u16::try_from(num).map(Literal::u16_suffixed).ok(),
        "u32" => u32::try_from(num).map(Literal::u32_suffixed).ok(),
        "u64" => u64::try_from(num).map(Literal::u64_suffixed).ok(),
        "u128" => u128::try_from(num).map(Literal::u128_suffixed).ok(),
        "usize" => usize::try_from(num).map(Literal::usize_suffixed).ok(),
        "i8" => i8::try_from(num).map(Literal::i8_suffixed).ok(),
        "i16" => i16::try_from(num).map(Literal::i16_suffixed).ok(),
        "i32" => i32::try_from(num).map(Literal::i32_suffixed).ok(),
        "i64" => i64::try_from(num).map(Literal::i64_suffixed).ok(),
        "i128" => Some(Literal::i128_suffixed(num)),
        "isize" => isize::try_from(num).map(Literal::isize_suffixed).ok(),
        _ => None,
    }
    .ok_or_else(|| {
        Error::new(
            span,
            format!("integer `{num}` for field `{field_name}` is out of range for `{ty_name}`"),
        )
    })?;
    Ok(quote! { #lit })
}

fn emit_float(
    node: &ConfigNode,
    ty_name: &str,
    field_name: &str,
    span: Span,
) -> Result<TokenStream> {
    let value = match *node {
        ConfigNode::Float(num) => num,
        ConfigNode::Int(num) => {
            let text = num.to_string();
            text.parse::<f64>().map_err(|err| {
                Error::new(
                    span,
                    format!(
                        "integer `{num}` for field `{field_name}` cannot convert to `{ty_name}`: {err}"
                    ),
                )
            })?
        }
        ConfigNode::Null
        | ConfigNode::Bool(_)
        | ConfigNode::Str(_)
        | ConfigNode::Seq(_)
        | ConfigNode::Map(_) => return Err(type_mismatch(ty_name, node, field_name, span)),
    };
    if !value.is_finite() {
        return Err(Error::new(
            span,
            format!("field `{field_name}` expects a finite `{ty_name}`"),
        ));
    }
    let lit = if ty_name == "f32" {
        let text = value.to_string();
        let parsed = text
            .parse::<f32>()
            .ok()
            .filter(|candidate| candidate.is_finite())
            .ok_or_else(|| {
                Error::new(
                    span,
                    format!("float `{value}` for field `{field_name}` is out of range for `f32`"),
                )
            })?;
        if value != 0.0 && parsed == 0.0 {
            return Err(Error::new(
                span,
                format!("float `{value}` for field `{field_name}` underflows `f32`"),
            ));
        }
        Literal::f32_suffixed(parsed)
    } else {
        Literal::f64_suffixed(value)
    };
    Ok(quote! { #lit })
}

fn emit_non_zero(
    node: &ConfigNode,
    full_ty: &Type,
    ty_name: &str,
    field_name: &str,
    span: Span,
) -> Result<TokenStream> {
    let ConfigNode::Int(num) = *node else {
        return Err(type_mismatch(ty_name, node, field_name, span));
    };
    if num == 0 {
        return Err(Error::new(
            span,
            format!("field `{field_name}` of type `{ty_name}` cannot be 0"),
        ));
    }
    let prim_name = ty_name
        .strip_prefix("NonZero")
        .map_or_default(str::to_ascii_lowercase);
    let int_lit = emit_int(node, &prim_name, field_name, span)?;
    Ok(quote! {
        const {
            match #full_ty::new(#int_lit) {
                ::core::option::Option::Some(value) => value,
                ::core::option::Option::None => ::core::panic!("non-zero constant validated at macro time"),
            }
        }
    })
}

fn emit_duration(node: &ConfigNode, field_name: &str, span: Span) -> Result<TokenStream> {
    let text = expect_str(
        node,
        r#"Duration string such as `"5s"` or `"250ms"`"#,
        field_name,
        span,
    )?;
    let trimmed = text.trim();
    let (digits, unit) = split_duration(trimmed).ok_or_else(|| {
        Error::new(
            span,
            format!(
                r#"invalid Duration `{text}` for field `{field_name}`; use a suffix like `"250ms"`, `"10s"`, `"5m"`, or `"1h"`"#
            ),
        )
    })?;
    let amount: u64 = digits.parse().map_err(|err| {
        Error::new(
            span,
            format!("invalid Duration magnitude `{digits}` for field `{field_name}`: {err}"),
        )
    })?;
    let lit = Literal::u64_suffixed(amount);
    match unit {
        "ns" => Ok(quote! { ::core::time::Duration::from_nanos(#lit) }),
        "us" => Ok(quote! { ::core::time::Duration::from_micros(#lit) }),
        "ms" => Ok(quote! { ::core::time::Duration::from_millis(#lit) }),
        "s" => Ok(quote! { ::core::time::Duration::from_secs(#lit) }),
        "m" => {
            let secs = amount.checked_mul(60).ok_or_else(|| {
                Error::new(span, format!("Duration `{text}` overflows u64 seconds"))
            })?;
            let secs_lit = Literal::u64_suffixed(secs);
            Ok(quote! { ::core::time::Duration::from_secs(#secs_lit) })
        }
        "h" => {
            let secs = amount.checked_mul(3600).ok_or_else(|| {
                Error::new(span, format!("Duration `{text}` overflows u64 seconds"))
            })?;
            let secs_lit = Literal::u64_suffixed(secs);
            Ok(quote! { ::core::time::Duration::from_secs(#secs_lit) })
        }
        _ => Err(Error::new(
            span,
            format!("unsupported Duration unit `{unit}` for field `{field_name}`"),
        )),
    }
}

fn split_duration(text: &str) -> Option<(&str, &str)> {
    for unit in MacroDefaults::get().duration_units() {
        if let Some(digits) = text.strip_suffix(unit.as_str())
            && !digits.is_empty()
            && digits.chars().all(|ch| ch.is_ascii_digit())
        {
            return Some((digits, unit.as_str()));
        }
    }
    None
}

fn expect_str<'a>(
    node: &'a ConfigNode,
    expected: &str,
    field_name: &str,
    span: Span,
) -> Result<&'a str> {
    match node {
        ConfigNode::Str(text) => Ok(text.as_str()),
        ConfigNode::Null
        | ConfigNode::Bool(_)
        | ConfigNode::Int(_)
        | ConfigNode::Float(_)
        | ConfigNode::Seq(_)
        | ConfigNode::Map(_) => Err(type_mismatch(expected, node, field_name, span)),
    }
}

fn expect_seq<'a>(
    node: &'a ConfigNode,
    expected: &str,
    field_name: &str,
    span: Span,
) -> Result<&'a [ConfigNode]> {
    match node {
        ConfigNode::Seq(items) => Ok(items.as_slice()),
        ConfigNode::Null
        | ConfigNode::Bool(_)
        | ConfigNode::Int(_)
        | ConfigNode::Float(_)
        | ConfigNode::Str(_)
        | ConfigNode::Map(_) => Err(type_mismatch(expected, node, field_name, span)),
    }
}

fn type_args(segment: &PathSegment) -> impl Iterator<Item = &Type> {
    let slice = match &segment.arguments {
        PathArguments::AngleBracketed(args) => Some(args.args.iter()),
        PathArguments::None | PathArguments::Parenthesized(_) => None,
    };
    slice.into_iter().flatten().filter_map(|arg| match arg {
        GenericArgument::Type(inner) => Some(inner),
        GenericArgument::Lifetime(_)
        | GenericArgument::Const(_)
        | GenericArgument::AssocType(_)
        | GenericArgument::AssocConst(_)
        | GenericArgument::Constraint(_)
        | _ => None,
    })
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

fn require_runtime(mode: ConstMode, ty_name: &str, field_name: &str, span: Span) -> Result<()> {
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

fn type_mismatch(expected: &str, found: &ConfigNode, field_name: &str, span: Span) -> Error {
    Error::new(
        span,
        format!(
            "field `{field_name}` expects {expected}, found {}",
            found.label()
        ),
    )
}

fn unsupported_field(ty: &Type, field_name: &str, span: Span) -> Error {
    Error::new(
        span.join(ty.span()).unwrap_or(span),
        format!(
            "unsupported field type for `{field_name}` in `#[derive(Defaults)]`; add `#[bok(nested)]`, `#[bok(with = |raw: T| ...)]`, or `#[bok(default = ...)]`"
        ),
    )
}
