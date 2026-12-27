//! Parenthesized compound attribute parsers (`derive(...)`, `into_future(...)`,
//! `getter(...)`, `inline(...)`, `on(...)`, `map = |...|`, `each = "..."`,
//! `default [= expr]`) built directly over generated sub-grammar ASTs.

use proc_macro2::{Span, TokenStream};
use quote::quote;
#[cfg(feature = "builder")]
use syn::Visibility;
use syn::parse::ParseStream;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::token::Paren;
use syn::{Expr, ExprClosure, Meta, Path as RustPath, Result, Token, Type, parenthesized};
#[cfg(any(feature = "with", feature = "builder"))]
use syn::{GenericArgument, PathArguments, ReturnType, TypePath};

#[cfg(any(feature = "with", feature = "builder"))]
use super::generated::atoms::InputConvAtom;
#[cfg(feature = "builder")]
use super::generated::sub_grammars::IntoFutureClause;
use super::generated::sub_grammars::{DeriveTrait, EachClause, GetterFieldClause, InlineClause};
#[cfg(any(
    feature = "with",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use super::parse::AttrSlot;
use super::parse::parse_ident_stem;
#[cfg(any(
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use super::policies::DefaultFallback;
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
use super::policies::InlineMode;
#[cfg(feature = "partial")]
use super::policies::PartialNestedMode;
#[cfg(feature = "builder")]
use super::policies::{
    BuilderDerives, BuilderGetterConfig, BuilderGetterToggle, GetterReturn, IntoFutureMode,
    PrefixPolicy,
};
#[cfg(any(feature = "with", feature = "builder"))]
use super::policies::{EachSpec, FieldConv, IntoPolicy};
use crate::error::MacroError;
#[cfg(not(any(feature = "with", feature = "builder")))]
use crate::type_pattern::validate_on_rule;
#[cfg(any(feature = "with", feature = "builder"))]
use crate::type_pattern::{OnRule, parse_on_rule};

/// Parses `map = |a: T| ...` closure expression.
pub(crate) fn parse_map_closure(input: ParseStream<'_>) -> Result<ExprClosure> {
    input.parse::<Token![=]>()?;
    let expr: Expr = input.parse()?;
    if let Expr::Closure(closure) = expr {
        Ok(closure)
    } else {
        Err(MacroError::InvalidUsage {
            message: String::from("`#[bok(map = ...)]` expects a typed closure `|a: T| ...`"),
            help: Some(
                "use `#[bok(try_into)]`, `#[bok(from_str)]`, or `#[bok(clone)]` for std conversions",
            ),
            span: expr.span(),
        }
        .into())
    }
}

/// Converts a parsed `map` closure into [`FieldConv::Map`].
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) fn conv_from_map_closure(closure: ExprClosure) -> FieldConv {
    let fallible_err = extract_result_err(&closure.output).map(Box::new);
    FieldConv::Map {
        closure,
        fallible_err,
    }
}

/// Parses `map = |a: T| ...` into [`FieldConv::Map`].
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) fn parse_map_conv(input: ParseStream<'_>) -> Result<FieldConv> {
    Ok(conv_from_map_closure(parse_map_closure(input)?))
}

/// Validates `map = |a: T| ...` syntax when setter derives are disabled.
#[cfg(not(any(feature = "with", feature = "builder")))]
pub(crate) fn parse_map_conv(input: ParseStream<'_>) -> Result<()> {
    let _ = parse_map_closure(input)?;
    Ok(())
}

/// Parses `each = "method"` or `each(name = "method", into | exact)` into
/// [`EachSpec`].
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) fn parse_each_atom(span: Span, input: ParseStream<'_>) -> Result<EachSpec> {
    if input.peek(Paren) {
        let content;
        parenthesized!(content in input);
        let mut name: AttrSlot<String> = AttrSlot::default();
        let mut into_override: AttrSlot<IntoPolicy> = AttrSlot::default();
        let clauses = Punctuated::<EachClause, Token![,]>::parse_terminated(&content)?;
        for clause in clauses {
            match clause {
                EachClause::Name(stem, s) => name.set(stem, s, "each(name)")?,
                EachClause::Input(InputConvAtom(policy, s)) => {
                    into_override.set(policy, s, "each(into/exact)")?;
                }
            }
        }
        let Some((method, method_span)) = name.pair() else {
            return Err(MacroError::InvalidUsage {
                message: String::from(r#"`#[bok(each(...))]` requires `name = "..."`"#),
                help: Some(
                    r#"write `#[bok(each = "add_item")]` or `#[bok(each(name = "add_item", into))]`"#,
                ),
                span,
            }
            .into());
        };
        return Ok(EachSpec {
            method: method.clone(),
            into_override: into_override.copied(),
            span: method_span,
        });
    }
    if input.peek(Token![=]) {
        let (method, method_span) = parse_ident_stem(input, "each")?;
        return Ok(EachSpec {
            method,
            into_override: None,
            span: method_span,
        });
    }
    Err(MacroError::InvalidUsage {
        message: String::from(
            r#"expected `#[bok(each = "method")]` or `#[bok(each(name = "method", into))]`"#,
        ),
        help: None,
        span,
    }
    .into())
}

/// Validates `each = "method"` or `each(...)` when setter derives are disabled.
#[cfg(not(any(feature = "with", feature = "builder")))]
pub(crate) fn parse_each_atom(span: Span, input: ParseStream<'_>) -> Result<()> {
    if input.peek(Paren) {
        let content;
        parenthesized!(content in input);
        let _ = Punctuated::<EachClause, Token![,]>::parse_terminated(&content)?;
        return Ok(());
    }
    if input.peek(Token![=]) {
        let _ = parse_ident_stem(input, "each")?;
        return Ok(());
    }
    Err(MacroError::InvalidUsage {
        message: String::from(
            r#"expected `#[bok(each = "method")]` or `#[bok(each(name = "method", into))]`"#,
        ),
        help: None,
        span,
    }
    .into())
}

/// Parses `default` or `default = <expr>`.
#[cfg(any(
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) fn parse_fallback_atom(input: ParseStream<'_>) -> Result<DefaultFallback> {
    if input.peek(Token![=]) {
        input.parse::<Token![=]>()?;
        Ok(DefaultFallback::Expr(Box::new(input.parse()?)))
    } else {
        Ok(DefaultFallback::TraitDefault)
    }
}

/// Validates `default` / `default = <expr>` when builder/defaults are disabled.
#[cfg(not(any(
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
)))]
pub(crate) fn parse_fallback_atom(input: ParseStream<'_>) -> Result<()> {
    if input.peek(Token![=]) {
        input.parse::<Token![=]>()?;
        let _: Expr = input.parse()?;
    }
    Ok(())
}

/// Parses `#[bok(inline)]` or `#[bok(inline(default))]`.
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
pub(crate) fn parse_inline_atom(input: ParseStream<'_>) -> Result<InlineMode> {
    if !input.peek(Paren) {
        return Ok(InlineMode::Strict);
    }
    let content;
    parenthesized!(content in input);
    let mut saw_default: AttrSlot<()> = AttrSlot::default();
    let clauses = Punctuated::<InlineClause, Token![,]>::parse_terminated(&content)?;
    for clause in clauses {
        match clause {
            InlineClause::Default(span) => saw_default.set_flag(span, "inline(default)")?,
        }
    }
    Ok(if saw_default.is_set() { InlineMode::WithDefault } else { InlineMode::Strict })
}

/// Validates `#[bok(inline)]` / `#[bok(inline(default))]` when defaults is off.
#[cfg(not(any(feature = "defaults-toml", feature = "defaults-yaml")))]
pub(crate) fn parse_inline_atom(input: ParseStream<'_>) -> Result<()> {
    if !input.peek(Paren) {
        return Ok(());
    }
    let content;
    parenthesized!(content in input);
    let _ = Punctuated::<InlineClause, Token![,]>::parse_terminated(&content)?;
    Ok(())
}

/// Parses `#[bok(on(TypePattern, ...))]`.
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) fn parse_on_atom(input: ParseStream<'_>) -> Result<OnRule> {
    let content;
    parenthesized!(content in input);
    parse_on_rule(&content)
}

/// Validates `#[bok(on(TypePattern, ...))]` when setter derives are disabled.
#[cfg(not(any(feature = "with", feature = "builder")))]
pub(crate) fn parse_on_atom(input: ParseStream<'_>) -> Result<()> {
    let content;
    parenthesized!(content in input);
    validate_on_rule(&content)
}

/// Parses `#[bok(derive(Clone, Debug, PartialEq, Eq))]`.
#[cfg(feature = "builder")]
pub(crate) fn parse_derive_atom(span: Span, input: ParseStream<'_>) -> Result<BuilderDerives> {
    if !input.peek(Paren) {
        return Err(MacroError::InvalidUsage {
            message: String::from("expected `#[bok(derive(Clone, Debug, PartialEq, Eq))]`"),
            help: None,
            span,
        }
        .into());
    }
    let content;
    parenthesized!(content in input);
    let traits = Punctuated::<DeriveTrait, Token![,]>::parse_terminated(&content)?;
    let mut derives = BuilderDerives::default();
    for entry in traits {
        match entry {
            DeriveTrait::Clone(s) => {
                if derives.has_clone() {
                    return Err(MacroError::DuplicateOption {
                        group: "derive(Clone)",
                        span: s,
                    }
                    .into());
                }
                derives.enable_clone();
            }
            DeriveTrait::Debug(s) => {
                if derives.has_debug() {
                    return Err(MacroError::DuplicateOption {
                        group: "derive(Debug)",
                        span: s,
                    }
                    .into());
                }
                derives.enable_debug();
            }
            DeriveTrait::PartialEq(s) => {
                if derives.has_partial_eq() {
                    return Err(MacroError::DuplicateOption {
                        group: "derive(PartialEq)",
                        span: s,
                    }
                    .into());
                }
                derives.enable_partial_eq();
            }
            DeriveTrait::Eq(s) => {
                if derives.has_eq() {
                    return Err(MacroError::DuplicateOption {
                        group: "derive(Eq)",
                        span: s,
                    }
                    .into());
                }
                derives.enable_eq();
            }
        }
    }
    if derives.has_eq() && !derives.has_partial_eq() {
        return Err(MacroError::InvalidUsage {
            message: String::from("`#[bok(derive(Eq))]` requires `PartialEq`"),
            help: Some("write `#[bok(derive(PartialEq, Eq))]`"),
            span,
        }
        .into());
    }
    Ok(derives)
}

/// Validates `#[bok(derive(...))]` when `builder` is disabled.
#[cfg(not(feature = "builder"))]
pub(crate) fn parse_derive_atom(span: Span, input: ParseStream<'_>) -> Result<()> {
    if !input.peek(Paren) {
        return Err(MacroError::InvalidUsage {
            message: String::from("expected `#[bok(derive(Clone, Debug, PartialEq, Eq))]`"),
            help: None,
            span,
        }
        .into());
    }
    let content;
    parenthesized!(content in input);
    let _ = Punctuated::<DeriveTrait, Token![,]>::parse_terminated(&content)?;
    Ok(())
}

/// Parses `#[bok(into_future)]` or `#[bok(into_future(local | send))]`.
#[cfg(feature = "builder")]
pub(crate) fn parse_into_future_atom(input: ParseStream<'_>) -> Result<IntoFutureMode> {
    if !input.peek(Paren) {
        return Ok(IntoFutureMode::Send);
    }
    let content;
    parenthesized!(content in input);
    let mut mode: AttrSlot<IntoFutureMode> = AttrSlot::default();
    let clauses = Punctuated::<IntoFutureClause, Token![,]>::parse_terminated(&content)?;
    for clause in clauses {
        match clause {
            IntoFutureClause::Local(span) => {
                mode.set(IntoFutureMode::Local, span, "into_future(local/send)")?;
            }
            IntoFutureClause::Send(span) => {
                mode.set(IntoFutureMode::Send, span, "into_future(local/send)")?;
            }
        }
    }
    Ok(mode.unwrap_or(IntoFutureMode::Send))
}

/// Parses `#[bok(getter)]`, `#[bok(getter = "name")]`, or
/// `#[bok(getter(...))]`.
#[cfg(feature = "builder")]
pub(crate) fn parse_field_getter_enabled(
    span: Span,
    input: ParseStream<'_>,
) -> Result<BuilderGetterToggle> {
    if input.peek(Token![=]) {
        let (name, _) = parse_ident_stem(input, "getter")?;
        return Ok(BuilderGetterToggle::Enabled(BuilderGetterConfig {
            name: Some(name),
            ..BuilderGetterConfig::default()
        }));
    }
    if !input.peek(Paren) {
        return Ok(BuilderGetterToggle::Enabled(BuilderGetterConfig::default()));
    }
    let content;
    parenthesized!(content in input);
    let mut name: AttrSlot<String> = AttrSlot::default();
    let mut prefix: AttrSlot<PrefixPolicy> = AttrSlot::default();
    let mut vis: AttrSlot<Visibility> = AttrSlot::default();
    let mut mode: AttrSlot<GetterReturn> = AttrSlot::default();

    let clauses = Punctuated::<GetterFieldClause, Token![,]>::parse_terminated(&content)?;
    for clause in clauses {
        match clause {
            GetterFieldClause::Name(stem, s) => name.set(stem, s, "getter(name)")?,
            GetterFieldClause::Prefix(policy, s) => {
                prefix.set(policy, s, "getter(prefix/no_prefix)")?;
            }
            GetterFieldClause::Vis(v, s) => vis.set(v, s, "getter(vis)")?,
            GetterFieldClause::View(view, s) => mode.set(view, s, "getter(copy/ref/deref)")?,
        }
    }
    if name.is_set() && prefix.is_set() {
        return Err(MacroError::Conflict {
            left: "getter(name = ...)",
            right: "getter(prefix/no_prefix)",
            span,
        }
        .into());
    }
    Ok(BuilderGetterToggle::Enabled(BuilderGetterConfig {
        name: name.get().cloned(),
        prefix: prefix.get().cloned().unwrap_or_default(),
        vis: vis.get().cloned(),
        mode: mode.unwrap_or(GetterReturn::Smart),
    }))
}

/// Parses `nested` or `nested = <PartialType>` inside `#[bok(partial(...))]`.
#[cfg(feature = "partial")]
pub(crate) fn parse_partial_nested(input: ParseStream<'_>) -> Result<PartialNestedMode> {
    if input.peek(Token![=]) {
        input.parse::<Token![=]>()?;
        let ty: Type = input.parse()?;
        Ok(PartialNestedMode::Custom(Box::new(ty)))
    } else {
        Ok(PartialNestedMode::Auto)
    }
}

/// Validates `nested [= Type]` when `partial` is disabled.
#[cfg(not(feature = "partial"))]
pub(crate) fn parse_partial_nested(input: ParseStream<'_>) -> Result<()> {
    if input.peek(Token![=]) {
        input.parse::<Token![=]>()?;
        let _ty: Type = input.parse()?;
    }
    Ok(())
}

/// Parses `derive(Clone, Debug, serde::Deserialize, ...)` inside
/// `#[bok(partial(...))]`.
#[cfg(feature = "partial")]
pub(crate) fn parse_partial_derives(input: ParseStream<'_>) -> Result<Vec<RustPath>> {
    let content;
    parenthesized!(content in input);
    let paths = Punctuated::<RustPath, Token![,]>::parse_terminated(&content)?;
    if paths.is_empty() {
        return Err(MacroError::InvalidUsage {
            message: String::from("`#[bok(partial(derive(...)))]` requires at least one trait"),
            help: Some("remove empty `derive()` or use `no_derive` to clear defaults"),
            span: content.span(),
        }
        .into());
    }
    Ok(paths.into_iter().collect())
}

/// Validates `partial(derive(...))` when `partial` is disabled.
#[cfg(not(feature = "partial"))]
pub(crate) fn parse_partial_derives(input: ParseStream<'_>) -> Result<()> {
    let content;
    parenthesized!(content in input);
    let paths = Punctuated::<RustPath, Token![,]>::parse_terminated(&content)?;
    if paths.is_empty() {
        return Err(MacroError::InvalidUsage {
            message: String::from("`#[bok(partial(derive(...)))]` requires at least one trait"),
            help: Some("remove empty `derive()` or use `no_derive` to clear defaults"),
            span: content.span(),
        }
        .into());
    }
    Ok(())
}

/// Parses `attr(serde(default), allow(...))` forwarded onto the partial item or
/// field.
#[cfg(feature = "partial")]
pub(crate) fn parse_partial_attrs(input: ParseStream<'_>) -> Result<Vec<TokenStream>> {
    parse_partial_attr_list(input)
}

/// Validates `partial(attr(...))` when `partial` is disabled.
#[cfg(not(feature = "partial"))]
pub(crate) fn parse_partial_attrs(input: ParseStream<'_>) -> Result<()> {
    let _ = parse_partial_attr_list(input)?;
    Ok(())
}

fn parse_partial_attr_list(input: ParseStream<'_>) -> Result<Vec<TokenStream>> {
    let content;
    parenthesized!(content in input);
    let metas = Punctuated::<Meta, Token![,]>::parse_terminated(&content)?;
    if metas.is_empty() {
        return Err(MacroError::InvalidUsage {
            message: String::from("`#[bok(partial(attr(...)))]` requires at least one attribute"),
            help: None,
            span: content.span(),
        }
        .into());
    }
    Ok(metas.into_iter().map(|meta| quote! { #[#meta] }).collect())
}

/// Validates `#[bok(getter...)]` syntax when `builder` is disabled.
#[cfg(not(feature = "builder"))]
pub(crate) fn parse_field_getter_enabled(_span: Span, input: ParseStream<'_>) -> Result<()> {
    if input.peek(Token![=]) {
        let _ = parse_ident_stem(input, "getter")?;
        return Ok(());
    }
    if !input.peek(Paren) {
        return Ok(());
    }
    let content;
    parenthesized!(content in input);
    let _ = Punctuated::<GetterFieldClause, Token![,]>::parse_terminated(&content)?;
    Ok(())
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
