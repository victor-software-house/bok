//! Scalar, numeric, `Duration`, `NonZero`, and `core::net` emitters for
//! `#[derive(Defaults)]`.

use core::fmt::Display;
use core::str::FromStr;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};

use proc_macro2::{Literal, Span, TokenStream};
use quote::quote;
use syn::spanned::Spanned;
use syn::{Error, Expr, Ident, PathSegment, Result, Type, TypeArray, TypePath, TypeReference};

use super::node::ConfigNode;
use crate::classify::type_args;
use crate::defaults::{DURATION_SPECS, DurationSpec};

pub(super) fn emit_char(node: &ConfigNode, field_name: &str, span: Span) -> Result<TokenStream> {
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

pub(super) fn emit_int(
    node: &ConfigNode,
    ty_name: &str,
    field_name: &str,
    span: Span,
) -> Result<TokenStream> {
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

pub(super) fn emit_float(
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
    let lit = match ty_name {
        "f32" => {
            let text = value.to_string();
            let parsed = text
                .parse::<f32>()
                .ok()
                .filter(|candidate| candidate.is_finite())
                .ok_or_else(|| {
                    Error::new(
                        span,
                        format!(
                            "float `{value}` for field `{field_name}` is out of range for `f32`"
                        ),
                    )
                })?;
            if value != 0.0 && parsed == 0.0 {
                return Err(Error::new(
                    span,
                    format!("float `{value}` for field `{field_name}` underflows `f32`"),
                ));
            }
            Literal::f32_suffixed(parsed)
        }
        _ => Literal::f64_suffixed(value),
    };
    Ok(quote! { #lit })
}

pub(super) fn emit_non_zero(
    node: &ConfigNode,
    full_ty: &Type,
    ty_name: &str,
    segment: &PathSegment,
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
    let prim_name = if ty_name == "NonZero" {
        let Some(Type::Path(inner_path)) = type_args(segment).next() else {
            return Err(unsupported_field(full_ty, field_name, span));
        };
        inner_path
            .path
            .segments
            .last()
            .map_or_else(String::new, |seg| seg.ident.to_string())
    } else {
        ty_name
            .strip_prefix("NonZero")
            .map_or_default(str::to_ascii_lowercase)
    };
    let int_lit = emit_int(node, &prim_name, field_name, span)?;
    Ok(quote! {
        const {
            match <#full_ty>::new(#int_lit) {
                ::core::option::Option::Some(value) => value,
                ::core::option::Option::None => loop {},
            }
        }
    })
}

pub(super) fn emit_duration(
    node: &ConfigNode,
    field_name: &str,
    span: Span,
) -> Result<TokenStream> {
    let text = expect_str(
        node,
        r#"Duration string such as `"5s"` or `"250ms"`"#,
        field_name,
        span,
    )?;
    let trimmed = text.trim();
    let (digits, spec) = split_duration(trimmed).ok_or_else(|| {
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
    let scaled = amount
        .checked_mul(spec.scale)
        .ok_or_else(|| Error::new(span, format!("Duration `{text}` overflows u64 seconds")))?;
    let lit = Literal::u64_suffixed(scaled);
    let ctor = Ident::new(spec.ctor, span);
    Ok(quote! { ::core::time::Duration::#ctor(#lit) })
}

pub(super) fn emit_net_addr(
    node: &ConfigNode,
    ty_name: &str,
    field_name: &str,
    span: Span,
) -> Result<TokenStream> {
    let text = expect_str(node, ty_name, field_name, span)?;
    match ty_name {
        "Ipv4Addr" => {
            let addr: Ipv4Addr = parse_net(text, ty_name, field_name, span)?;
            Ok(ipv4_tokens(addr))
        }
        "Ipv6Addr" => {
            let addr: Ipv6Addr = parse_net(text, ty_name, field_name, span)?;
            Ok(ipv6_tokens(addr))
        }
        "IpAddr" => {
            let addr: IpAddr = parse_net(text, ty_name, field_name, span)?;
            Ok(match addr {
                IpAddr::V4(v4) => {
                    let inner = ipv4_tokens(v4);
                    quote! { ::core::net::IpAddr::V4(#inner) }
                }
                IpAddr::V6(v6) => {
                    let inner = ipv6_tokens(v6);
                    quote! { ::core::net::IpAddr::V6(#inner) }
                }
            })
        }
        "SocketAddrV4" => {
            let addr: SocketAddrV4 = parse_net(text, ty_name, field_name, span)?;
            Ok(sock_v4_tokens(addr))
        }
        "SocketAddrV6" => {
            let addr: SocketAddrV6 = parse_net(text, ty_name, field_name, span)?;
            Ok(sock_v6_tokens(addr))
        }
        "SocketAddr" => {
            let addr: SocketAddr = parse_net(text, ty_name, field_name, span)?;
            Ok(match addr {
                SocketAddr::V4(v4) => {
                    let inner = sock_v4_tokens(v4);
                    quote! { ::core::net::SocketAddr::V4(#inner) }
                }
                SocketAddr::V6(v6) => {
                    let inner = sock_v6_tokens(v6);
                    quote! { ::core::net::SocketAddr::V6(#inner) }
                }
            })
        }
        _ => Err(Error::new(
            span,
            format!("unsupported net type `{ty_name}`"),
        )),
    }
}

fn parse_net<T: FromStr<Err: Display>>(
    text: &str,
    ty_name: &str,
    field_name: &str,
    span: Span,
) -> Result<T> {
    text.parse().map_err(|err| {
        Error::new(
            span,
            format!("invalid `{ty_name}` `{text}` for field `{field_name}`: {err}"),
        )
    })
}

fn ipv4_tokens(addr: Ipv4Addr) -> TokenStream {
    let [a, b, c, d] = addr.octets();
    quote! { ::core::net::Ipv4Addr::new(#a, #b, #c, #d) }
}

fn ipv6_tokens(addr: Ipv6Addr) -> TokenStream {
    let [s0, s1, s2, s3, s4, s5, s6, s7] = addr.segments();
    quote! { ::core::net::Ipv6Addr::new(#s0, #s1, #s2, #s3, #s4, #s5, #s6, #s7) }
}

fn sock_v4_tokens(addr: SocketAddrV4) -> TokenStream {
    let ip = ipv4_tokens(*addr.ip());
    let port = addr.port();
    quote! { ::core::net::SocketAddrV4::new(#ip, #port) }
}

fn sock_v6_tokens(addr: SocketAddrV6) -> TokenStream {
    let ip = ipv6_tokens(*addr.ip());
    let port = addr.port();
    let flow = addr.flowinfo();
    let scope = addr.scope_id();
    quote! { ::core::net::SocketAddrV6::new(#ip, #port, #flow, #scope) }
}

fn split_duration(text: &str) -> Option<(&str, &'static DurationSpec)> {
    DURATION_SPECS.iter().find_map(|spec| {
        let digits = text.strip_suffix(spec.suffix)?;
        (!digits.is_empty() && digits.chars().all(|ch| ch.is_ascii_digit()))
            .then_some((digits, spec))
    })
}

pub(super) fn expect_str<'a>(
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

pub(super) fn expect_seq<'a>(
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

pub(super) fn type_mismatch(
    expected: &str,
    found: &ConfigNode,
    field_name: &str,
    span: Span,
) -> Error {
    Error::new(
        span,
        format!(
            "field `{field_name}` expects {expected}, found {}",
            found.label()
        ),
    )
}

pub(super) enum FieldShape<'a> {
    SharedRef(&'a Type),
    Array(&'a Type, &'a Expr),
    Path(&'a PathSegment),
}

pub(super) fn classify_field_shape<'a>(
    ty: &'a Type,
    field_name: &str,
    span: Span,
) -> Result<FieldShape<'a>> {
    match ty {
        Type::Reference(TypeReference {
            elem,
            mutability: None,
            and_token: _,
            lifetime: _,
            attrs: _,
        }) => Ok(FieldShape::SharedRef(elem)),
        Type::Array(TypeArray {
            elem,
            len,
            bracket_token: _,
            semi_token: _,
            attrs: _,
        }) => Ok(FieldShape::Array(elem, len)),
        Type::Path(TypePath {
            qself: None,
            path,
            attrs: _,
        }) => path
            .segments
            .last()
            .map(FieldShape::Path)
            .ok_or_else(|| unsupported_field(ty, field_name, span)),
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

pub(super) fn unsupported_field(ty: &Type, field_name: &str, span: Span) -> Error {
    Error::new(
        span.join(ty.span()).unwrap_or(span),
        format!(
            "unsupported field type for `{field_name}` in `#[derive(Defaults)]`; add `#[bok(nested)]`, `#[bok(map = |raw: T| ...)]`, or `#[bok(default = ...)]`"
        ),
    )
}
