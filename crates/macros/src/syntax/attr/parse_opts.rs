//! Option parsers and identifier affix helpers for `#[bok(...)]`.

use proc_macro2::Span;
#[cfg(feature = "builder")]
use proc_macro2::TokenStream;
#[cfg(feature = "getters")]
use quote::format_ident;
#[cfg(feature = "builder")]
use quote::quote;
#[cfg(any(feature = "with", feature = "builder"))]
use syn::meta::ParseNestedMeta;
#[cfg(any(feature = "with", feature = "builder"))]
use syn::spanned::Spanned;
#[cfg(feature = "builder")]
use syn::token::Paren;
use syn::{Attribute, Error, Ident, Result, parse_str};
#[cfg(any(feature = "with", feature = "builder"))]
use syn::{Expr, GenericArgument, LitStr, Path, PathArguments, ReturnType, Type, TypePath};
#[cfg(feature = "builder")]
use syn::{Meta, Token};

#[cfg(any(feature = "with", feature = "builder"))]
use super::{AccumConv, AccumOp, CustomWithTarget, PushSpec, WithPathTarget};
#[cfg(feature = "builder")]
use super::{BuilderDerives, BuilderGetterConfig, GetterReturn, IntoFutureMode};
#[cfg(feature = "getters")]
use crate::defaults::MacroDefaults;

/// Extracts all `#[cfg(...)]` attributes from an item or field.
pub(crate) fn cfg_attrs(attrs: &[Attribute]) -> Vec<Attribute> {
    attrs
        .iter()
        .filter(|attr| attr.path().is_ident("cfg"))
        .cloned()
        .collect()
}

/// Combines one or more `#[cfg(...)]` attributes into a single predicate token
/// stream suitable for `#[cfg(#pred)]` and `#[cfg(not(#pred))]`.
#[cfg(feature = "builder")]
pub(crate) fn cfg_pred(attrs: &[Attribute]) -> Option<TokenStream> {
    let preds: Vec<TokenStream> = attrs
        .iter()
        .filter_map(|attr| match &attr.meta {
            Meta::List(list) if attr.path().is_ident("cfg") => Some(list.tokens.clone()),
            Meta::Path(_) | Meta::List(_) | Meta::NameValue(_) => None,
        })
        .collect();
    match preds.as_slice() {
        [] => None,
        [only] => Some(only.clone()),
        many => Some(quote! { all(#(#many),*) }),
    }
}

/// Validates and strips an optional leading `r#` from a `rename` stem.
pub(crate) fn normalize_stem(text: &str, span: Span) -> Result<String> {
    let stem = text.strip_prefix("r#").unwrap_or(text);
    if stem.is_empty() {
        return Err(Error::new(span, "`rename` must not be empty"));
    }
    if !is_ident_fragment(stem) {
        return Err(Error::new(
            span,
            "`rename` must be a valid Rust identifier stem",
        ));
    }
    Ok(stem.to_owned())
}

/// Validates a prefix string for generated method names.
pub(crate) fn validate_prefix(text: &str, span: Span) -> Result<()> {
    if !text.is_empty() && !is_ident_fragment(text) {
        return Err(Error::new(
            span,
            "`prefix` must be empty or a valid Rust identifier prefix",
        ));
    }
    Ok(())
}

fn is_ident_fragment(text: &str) -> bool {
    if text.is_empty() || text.contains(char::is_whitespace) || text.starts_with("r#") {
        return false;
    }
    parse_str::<Ident>(text).is_ok()
        || parse_str::<Ident>(&format!("r#{text}")).is_ok()
        || parse_str::<Ident>(&format!("{text}_")).is_ok()
}

/// Validates a suffix string for generated getter names.
#[cfg(feature = "getters")]
pub(crate) fn validate_suffix(text: &str, span: Span) -> Result<()> {
    if text.is_empty() {
        return Ok(());
    }
    if text.contains(char::is_whitespace)
        || text.starts_with("r#")
        || parse_str::<Ident>(&format!("a{text}")).is_err()
    {
        return Err(Error::new(
            span,
            "`suffix` must be empty or a valid Rust identifier suffix",
        ));
    }
    Ok(())
}

/// Builds a method name with an optional prefix and suffix.
#[cfg(feature = "getters")]
pub(crate) fn affixed_ident(prefix: &str, stem: &str, suffix: &str, span: Span) -> Result<Ident> {
    validate_prefix(prefix, span)?;
    validate_suffix(suffix, span)?;
    if prefix.is_empty() && suffix.is_empty() {
        if MacroDefaults::get().is_reserved_bare(stem) {
            return Err(Error::new(
                span,
                format!(
                    r#"cannot generate method `{stem}` without a prefix; add a prefix or `#[bok(rename = "...")]`"#
                ),
            ));
        }
        return if parse_str::<Ident>(stem).is_ok() {
            Ok(Ident::new(stem, span))
        } else {
            Ok(Ident::new_raw(stem, span))
        };
    }
    Ok(format_ident!("{prefix}{stem}{suffix}", span = span))
}

/// Parses `#[bok(derive(Clone, Debug, PartialEq, Eq))]`.
#[cfg(feature = "builder")]
pub(crate) fn parse_derive_list(
    meta: &ParseNestedMeta<'_>,
    derives: &mut BuilderDerives,
) -> Result<()> {
    if !meta.input.peek(Paren) {
        return Err(Error::new(
            meta.path.span(),
            "expected `#[bok(derive(Clone, Debug, PartialEq, Eq))]`",
        ));
    }
    meta.parse_nested_meta(|nested| {
        let span = nested.path.span();
        let Some(ident) = nested.path.get_ident() else {
            return Err(Error::new(
                span,
                "expected one of `Clone`, `Debug`, `PartialEq`, `Eq` inside `#[bok(derive(...))]`",
            ));
        };
        match ident.to_string().as_str() {
            "Clone" => derives.enable_clone(),
            "Debug" => derives.enable_debug(),
            "PartialEq" => derives.enable_partial_eq(),
            "Eq" => derives.enable_eq(),
            other => {
                return Err(Error::new(
                    span,
                    format!(
                        "unsupported builder derive `{other}`; expected `Clone`, `Debug`, `PartialEq`, or `Eq`"
                    ),
                ));
            }
        }
        Ok(())
    })
}

/// Parses `#[bok(getter)]`, `#[bok(getter = "name")]`, or
/// `#[bok(getter(...))]`.
#[cfg(feature = "builder")]
pub(crate) fn parse_builder_getter(meta: &ParseNestedMeta<'_>) -> Result<BuilderGetterConfig> {
    let mut cfg = BuilderGetterConfig::default();
    if meta.input.peek(Token![=]) {
        let lit: LitStr = meta.value()?.parse()?;
        cfg.name = Some(normalize_stem(&lit.value(), lit.span())?);
        return Ok(cfg);
    }
    if meta.input.peek(Paren) {
        meta.parse_nested_meta(|nested| {
            let span = nested.path.span();
            let Some(ident) = nested.path.get_ident() else {
                return Err(Error::new(
                    span,
                    "expected `name`, `vis`, `copy`, `ref`, or `deref` inside `#[bok(getter(...))]`",
                ));
            };
            match ident.to_string().as_str() {
                "name" => {
                    let lit: LitStr = nested.value()?.parse()?;
                    cfg.name = Some(normalize_stem(&lit.value(), lit.span())?);
                }
                "vis" => cfg.vis = Some(nested.value()?.parse()?),
                "copy" => cfg.mode = GetterReturn::Copy,
                "ref" => cfg.mode = GetterReturn::Ref,
                "deref" => cfg.mode = GetterReturn::Deref,
                other => {
                    return Err(Error::new(
                        span,
                        format!(
                            "unknown `#[bok(getter(...))]` option `{other}`; expected `name`, `vis`, `copy`, `ref`, or `deref`"
                        ),
                    ));
                }
            }
            Ok(())
        })?;
    }
    Ok(cfg)
}

/// Parses `#[bok(into_future)]` or `#[bok(into_future(local))]`.
#[cfg(feature = "builder")]
pub(crate) fn parse_into_future(meta: &ParseNestedMeta<'_>) -> Result<IntoFutureMode> {
    if !meta.input.peek(Paren) {
        return Ok(IntoFutureMode::Send);
    }
    let mut mode = IntoFutureMode::Send;
    meta.parse_nested_meta(|nested| {
        if nested.path.is_ident("local") {
            mode = IntoFutureMode::Local;
            Ok(())
        } else if nested.path.is_ident("send") {
            mode = IntoFutureMode::Send;
            Ok(())
        } else {
            Err(Error::new(
                nested.path.span(),
                "expected `local` or `send` inside `#[bok(into_future(...))]`",
            ))
        }
    })?;
    Ok(mode)
}

/// Parses `push`, `push_into`, `insert`, or `insert_into`.
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) fn parse_push_spec(
    meta: &ParseNestedMeta<'_>,
    op: AccumOp,
    conv: AccumConv,
) -> Result<PushSpec> {
    let lit: LitStr = meta.value()?.parse()?;
    let method = normalize_stem(&lit.value(), lit.span())?;
    Ok(PushSpec {
        op,
        method,
        conv,
        span: lit.span(),
    })
}

/// Parses `#[bok(with = |...| ...)]` or a built-in conversion path.
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) fn parse_with_target(meta: &ParseNestedMeta<'_>) -> Result<CustomWithTarget> {
    let expr: Expr = meta.value()?.parse()?;
    match expr {
        Expr::Closure(closure) => {
            let fallible_err = extract_result_err(&closure.output).map(Box::new);
            Ok(CustomWithTarget::Closure {
                closure,
                fallible_err,
            })
        }
        Expr::Path(expr_path) => {
            let target = classify_with_path(&expr_path.path, expr_path.span())?;
            Ok(CustomWithTarget::WellKnownPath {
                target,
                span: expr_path.span(),
            })
        }
        other @ (Expr::Array(_)
        | Expr::Assign(_)
        | Expr::Async(_)
        | Expr::Await(_)
        | Expr::Binary(_)
        | Expr::Block(_)
        | Expr::Break(_)
        | Expr::Call(_)
        | Expr::Cast(_)
        | Expr::Const(_)
        | Expr::Continue(_)
        | Expr::Field(_)
        | Expr::ForLoop(_)
        | Expr::Group(_)
        | Expr::If(_)
        | Expr::Index(_)
        | Expr::Infer(_)
        | Expr::Let(_)
        | Expr::Lit(_)
        | Expr::Loop(_)
        | Expr::Macro(_)
        | Expr::Match(_)
        | Expr::MethodCall(_)
        | Expr::Paren(_)
        | Expr::Range(_)
        | Expr::RawAddr(_)
        | Expr::Reference(_)
        | Expr::Repeat(_)
        | Expr::Return(_)
        | Expr::Struct(_)
        | Expr::Try(_)
        | Expr::TryBlock(_)
        | Expr::Tuple(_)
        | Expr::Unary(_)
        | Expr::Unsafe(_)
        | Expr::Verbatim(_)
        | Expr::While(_)
        | Expr::Yield(_)
        | _) => Err(Error::new(
            other.span(),
            "`#[bok(with = ...)]` expects a closure `|a: T| ...` or a path (`FromIterator::from_iter`, `From::from`, `TryFrom::try_from`, `FromStr::from_str`, `Clone::clone`)",
        )),
    }
}

#[cfg(any(feature = "with", feature = "builder"))]
fn classify_with_path(path: &Path, span: Span) -> Result<WithPathTarget> {
    let segs: Vec<String> = path
        .segments
        .iter()
        .map(|seg| seg.ident.to_string())
        .collect();
    let tail: Vec<&str> = segs.iter().map(String::as_str).collect();
    match tail.as_slice() {
        [.., "FromIterator", "from_iter"] | ["from_iter"] => Ok(WithPathTarget::FromIterator),
        [.., "From", "from"] => Ok(WithPathTarget::From),
        [.., "TryFrom", "try_from"] => Ok(WithPathTarget::TryFrom),
        [.., "FromStr", "from_str"] => Ok(WithPathTarget::FromStr),
        [.., "Clone", "clone"] => Ok(WithPathTarget::Clone),
        _ => Err(Error::new(
            span,
            "unsupported `#[bok(with = path)]` target; use `FromIterator::from_iter`, `From::from`, `TryFrom::try_from`, `FromStr::from_str`, `Clone::clone`, or a typed closure `|a: T| ...`",
        )),
    }
}

#[cfg(any(feature = "with", feature = "builder"))]
fn extract_result_err(output: &ReturnType) -> Option<Type> {
    let ReturnType::Type(_, ty) = output else {
        return None;
    };
    let Type::Path(TypePath {
        qself: None,
        path,
        attrs: _,
    }) = ty.as_ref()
    else {
        return None;
    };
    let seg = path.segments.last()?;
    if seg.ident != "Result" {
        return None;
    }
    let PathArguments::AngleBracketed(args) = &seg.arguments else {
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
    let _ok = types.next()?;
    let err = types.next()?;
    Some(err.clone())
}
