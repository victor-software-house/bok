//! Field resolution and nested unknown-key validation for
//! `#[derive(Defaults)]`.

use std::collections::BTreeMap;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::spanned::Spanned;
use syn::{Error, ExprClosure, Field, Ident, Pat, PatType, Path, Result};

use super::emit::{ConstMode, emit_typed_expr};
use super::emit_inline::emit_inline_field;
use super::node::ConfigNode;
use super::{DefaultsFieldOptions, DefaultsStructOptions, FallbackDefault, UnknownPolicy};
use crate::attr::{combine_error, raw_stem};
use crate::classify::option_inner;
use crate::suggest;

/// Tracks which config keys were consumed so nested dot-paths like
/// `#[bok(key = "a.b")]` still flag unknown sibling keys like `a.typo`.
#[derive(Default)]
enum ConsumedNode {
    /// Whole subtree consumed (leaf scalar, `#[bok(nested)]`, or `BTreeMap`).
    #[default]
    Whole,
    /// Only specific nested keys inside this mapping were consumed.
    Partial(BTreeMap<String, Self>),
}

impl ConsumedNode {
    fn mark_path(&mut self, segments: &[&str]) {
        let Some((&first, rest)) = segments.split_first() else {
            *self = Self::Whole;
            return;
        };
        if matches!(self, Self::Whole) {
            return;
        }
        let Self::Partial(children) = self else {
            return;
        };
        if rest.is_empty() {
            children.insert(first.to_owned(), Self::Whole);
        } else {
            children
                .entry(first.to_owned())
                .or_insert_with(|| Self::Partial(BTreeMap::new()))
                .mark_path(rest);
        }
    }

    fn new_partial() -> Self {
        Self::Partial(BTreeMap::new())
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal helper passing parsed struct context for defaults resolution"
)]
pub(super) fn resolve_struct_fields(
    fields: &[&Field],
    struct_opts: &DefaultsStructOptions,
    section: &ConfigNode,
    section_map: &BTreeMap<String, ConfigNode>,
    file_rel: &str,
    file_span: Span,
    mode: ConstMode,
    crate_path: &Path,
) -> Result<Vec<TokenStream>> {
    let mut consumed = ConsumedNode::new_partial();
    let mut field_inits = Vec::with_capacity(fields.len());
    let mut errors: Option<Error> = None;

    for field in fields {
        let Some(ident) = field.ident.as_ref() else {
            combine_error(
                &mut errors,
                Error::new(field.span(), "expected a named struct field"),
            );
            continue;
        };
        let field_opts = match DefaultsFieldOptions::parse(&field.attrs) {
            Ok(opts) => opts,
            Err(err) => {
                combine_error(&mut errors, err);
                continue;
            }
        };
        let field_stem = raw_stem(ident);
        let key_path = field_opts
            .key
            .as_ref()
            .map_or(field_stem.as_str(), |(key, _)| key.as_str());
        let segments: Vec<&str> = key_path.split('.').collect();
        if field_opts.skip.is_none() {
            consumed.mark_path(&segments);
        }

        match resolve_field_init(
            field,
            ident,
            key_path,
            &field_opts,
            section,
            mode,
            crate_path,
        ) {
            Ok(init) => field_inits.push(quote! { #ident: #init }),
            Err(err) => combine_error(&mut errors, err),
        }
    }

    if let Some(err) = errors {
        return Err(err);
    }

    let unknown_policy = struct_opts
        .unknown_policy
        .map_or(UnknownPolicy::Deny, |(policy, _)| policy);
    if unknown_policy == UnknownPolicy::Deny {
        check_unknown_keys(
            section_map,
            &consumed,
            "",
            struct_opts,
            file_rel,
            file_span,
            &mut errors,
        );
        if let Some(err) = errors {
            return Err(err);
        }
    }

    Ok(field_inits)
}

fn check_unknown_keys(
    map: &BTreeMap<String, ConfigNode>,
    consumed: &ConsumedNode,
    prefix: &str,
    struct_opts: &DefaultsStructOptions,
    file_rel: &str,
    file_span: Span,
    errors: &mut Option<Error>,
) {
    let ConsumedNode::Partial(children) = consumed else {
        return;
    };
    let expected: Vec<&str> = children.keys().map(String::as_str).collect();
    for (key, node) in map {
        let full_key = if prefix.is_empty() { key.clone() } else { format!("{prefix}.{key}") };
        match children.get(key) {
            None => {
                let hint = suggest::suffix(key, &expected);
                let section_desc = struct_opts.section.as_ref().map_or_else(
                    || format!("`{file_rel}`"),
                    |(s, _)| format!("section `{s}` in `{file_rel}`"),
                );
                combine_error(
                    errors,
                    Error::new(
                        file_span,
                        format!("unknown key `{full_key}` in {section_desc}{hint}"),
                    ),
                );
            }
            Some(ConsumedNode::Whole) => {}
            Some(child @ ConsumedNode::Partial(_)) => {
                if let Some(sub_map) = node.as_map() {
                    check_unknown_keys(
                        sub_map,
                        child,
                        &full_key,
                        struct_opts,
                        file_rel,
                        file_span,
                        errors,
                    );
                }
            }
        }
    }
}

fn resolve_field_init(
    field: &Field,
    ident: &Ident,
    key_path: &str,
    field_opts: &DefaultsFieldOptions,
    section: &ConfigNode,
    mode: ConstMode,
    crate_path: &Path,
) -> Result<TokenStream> {
    if field_opts.skip.is_some() {
        return emit_fallback(field_opts, mode, field.span());
    }
    if field_opts.nested.is_some() {
        let ty = &field.ty;
        return Ok(match mode {
            ConstMode::Const => quote! { <#ty>::DEFAULTS },
            ConstMode::Runtime => quote! { <#ty as ::core::default::Default>::default() },
        });
    }

    let Some(node) = section.lookup_dot_path(key_path) else {
        if field_opts.fallback.is_some() {
            return emit_fallback(field_opts, mode, field.span());
        }
        if option_inner(&field.ty).is_some() {
            return Ok(quote! { ::core::option::Option::None });
        }
        return Err(Error::new(
            ident.span(),
            format!("missing required defaults key `{key_path}` for field `{ident}`"),
        ));
    };

    if let Some((closure, closure_span)) = &field_opts.custom_with {
        return emit_custom_with_default(node, closure, key_path, mode, crate_path, *closure_span);
    }
    if let Some((inline_mode, inline_span)) = field_opts.inline {
        return emit_inline_field(
            node,
            &field.ty,
            key_path,
            mode,
            inline_mode,
            crate_path,
            inline_span,
        );
    }
    emit_typed_expr(node, &field.ty, key_path, mode, crate_path, ident.span())
}

fn emit_fallback(
    field_opts: &DefaultsFieldOptions,
    mode: ConstMode,
    span: Span,
) -> Result<TokenStream> {
    match &field_opts.fallback {
        Some((FallbackDefault::Expr(expr), _)) => Ok(quote! { #expr }),
        Some((FallbackDefault::TraitDefault, _)) | None => {
            if mode == ConstMode::Const {
                return Err(Error::new(
                    span,
                    "`#[bok(const_defaults)]` requires an explicit `#[bok(default = <const expr>)]` on skipped or omitted fields",
                ));
            }
            Ok(quote! { ::core::default::Default::default() })
        }
    }
}

fn emit_custom_with_default(
    node: &ConfigNode,
    closure: &ExprClosure,
    key_path: &str,
    mode: ConstMode,
    crate_path: &Path,
    span: Span,
) -> Result<TokenStream> {
    if mode == ConstMode::Const {
        return Err(Error::new(
            span,
            "`#[bok(with = |...| ...)]` cannot be used with `#[bok(const_defaults)]`",
        ));
    }
    if closure.inputs.len() != 1 {
        return Err(Error::new(
            span,
            "`#[bok(with = |raw: Type| ...)]` on `#[derive(Defaults)]` expects exactly one typed parameter",
        ));
    }
    let Some(Pat::Type(PatType {
        ty,
        pat: _,
        attrs: _,
        colon_token: _,
    })) = closure.inputs.first()
    else {
        return Err(Error::new(
            span,
            "`#[bok(with = |raw: Type| ...)]` requires an explicit parameter type",
        ));
    };
    let raw_expr = emit_typed_expr(node, ty, key_path, mode, crate_path, span)?;
    Ok(quote! { ::core::convert::identity(#closure)(#raw_expr) })
}
