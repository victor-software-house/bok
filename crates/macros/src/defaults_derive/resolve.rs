//! Field resolution and nested unknown-key validation for
//! `#[derive(Defaults)]`.

use std::collections::BTreeMap;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::spanned::Spanned;
use syn::{Error, ExprClosure, Field, Ident, Pat, PatType, Path as RustPath, Result};

use super::emit::emit_typed_expr;
use super::emit_inline::emit_inline_field;
use super::node::ConfigNode;
use super::{DefaultsFieldOptions, ResolvedPreset};
use crate::attr::{
    ConstMode, DefaultFallback, FieldInclusion, SelectedField, UnknownPolicy, raw_stem,
};
use crate::classify::option_inner;
use crate::error::{MacroError, combine_error, suggest};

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

pub(super) fn resolve_preset_fields(
    selected: &[SelectedField<'_, DefaultsFieldOptions>],
    preset: &ResolvedPreset,
    crate_path: &RustPath,
    section: &ConfigNode,
    section_map: &BTreeMap<String, ConfigNode>,
) -> Result<Vec<TokenStream>> {
    let mut consumed = ConsumedNode::new_partial();
    let mut field_inits = Vec::with_capacity(selected.len());
    let mut errors: Option<Error> = None;

    for SelectedField {
        field,
        ident,
        opts: field_opts,
        inclusion,
    } in selected
    {
        let field_stem = raw_stem(ident);
        let key_path = field_opts
            .key
            .get()
            .map_or(field_stem.as_str(), String::as_str);
        if inclusion.is_included() {
            let segments: Vec<&str> = key_path.split('.').collect();
            consumed.mark_path(&segments);
        }

        match resolve_field_init(
            field,
            ident,
            key_path,
            field_opts,
            *inclusion,
            section,
            preset.const_mode,
            crate_path,
        ) {
            Ok(init) => field_inits.push(quote! { #ident: #init }),
            Err(err) => combine_error(&mut errors, err),
        }
    }

    if let Some(err) = errors {
        return Err(err);
    }

    if preset.unknown_policy == UnknownPolicy::Deny {
        check_unknown_keys(section_map, &consumed, "", preset, &mut errors);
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
    preset: &ResolvedPreset,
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
                let section_desc = preset.section.as_ref().map_or_else(
                    || format!("`{}`", preset.file_rel),
                    |(section, _)| format!("section `{section}` in `{}`", preset.file_rel),
                );
                combine_error(
                    errors,
                    MacroError::InvalidUsage {
                        message: format!("unknown key `{full_key}` in {section_desc}{hint}"),
                        help: None,
                        span: preset.file_span,
                    }
                    .into(),
                );
            }
            Some(ConsumedNode::Whole) => {}
            Some(child @ ConsumedNode::Partial(_)) => {
                if let Some(sub_map) = node.as_map() {
                    check_unknown_keys(sub_map, child, &full_key, preset, errors);
                }
            }
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal helper resolving one struct field initializer against a preset section"
)]
fn resolve_field_init(
    field: &Field,
    ident: &Ident,
    key_path: &str,
    field_opts: &DefaultsFieldOptions,
    inclusion: FieldInclusion,
    section: &ConfigNode,
    mode: ConstMode,
    crate_path: &RustPath,
) -> Result<TokenStream> {
    if inclusion == FieldInclusion::Excluded {
        return emit_fallback(field_opts, mode, field.span());
    }
    if field_opts.nested.is_set() {
        let ty = &field.ty;
        return Ok(match mode {
            ConstMode::Const => quote! { <#ty>::DEFAULTS },
            ConstMode::Runtime => quote! { <#ty as ::core::default::Default>::default() },
        });
    }

    let Some(node) = section.lookup_dot_path(key_path) else {
        if field_opts.fallback.is_set() {
            return emit_fallback(field_opts, mode, field.span());
        }
        if option_inner(&field.ty).is_some() {
            return Ok(quote! { ::core::option::Option::None });
        }
        return Err(MacroError::InvalidUsage {
            message: format!("missing required defaults key `{key_path}` for field `{ident}`"),
            help: None,
            span: ident.span(),
        }
        .into());
    };

    if let Some((closure, closure_span)) = field_opts.map_closure.pair() {
        return emit_map_default(node, closure, key_path, mode, crate_path, closure_span);
    }
    if let Some((inline_mode, inline_span)) = field_opts.inline.pair() {
        return emit_inline_field(
            node,
            &field.ty,
            key_path,
            mode,
            *inline_mode,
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
    match field_opts.fallback.get() {
        Some(DefaultFallback::Expr(expr)) => Ok(quote! { #expr }),
        Some(DefaultFallback::TraitDefault) | None => {
            if mode == ConstMode::Const {
                return Err(MacroError::InvalidUsage {
                    message: String::from(
                        "`#[bok(const)]` requires an explicit `#[bok(default = <const expr>)]` on skipped or omitted fields",
                    ),
                    help: None,
                    span,
                }
                .into());
            }
            Ok(quote! { ::core::default::Default::default() })
        }
    }
}

fn emit_map_default(
    node: &ConfigNode,
    closure: &ExprClosure,
    key_path: &str,
    mode: ConstMode,
    crate_path: &RustPath,
    span: Span,
) -> Result<TokenStream> {
    if mode == ConstMode::Const {
        return Err(MacroError::InvalidUsage {
            message: String::from("`#[bok(map = |...| ...)]` cannot be used with `#[bok(const)]`"),
            help: None,
            span,
        }
        .into());
    }
    if closure.inputs.len() != 1 {
        return Err(MacroError::InvalidUsage {
            message: String::from(
                "`#[bok(map = |raw: Type| ...)]` on `#[derive(Defaults)]` expects exactly one typed parameter",
            ),
            help: None,
            span,
        }
        .into());
    }
    let Some(Pat::Type(PatType {
        ty,
        pat: _,
        attrs: _,
        colon_token: _,
    })) = closure.inputs.first()
    else {
        return Err(MacroError::InvalidUsage {
            message: String::from(
                "`#[bok(map = |raw: Type| ...)]` requires an explicit parameter type",
            ),
            help: None,
            span,
        }
        .into());
    };
    let raw_expr = emit_typed_expr(node, ty, key_path, mode, crate_path, span)?;
    Ok(quote! { ::core::convert::identity(#closure)(#raw_expr) })
}
