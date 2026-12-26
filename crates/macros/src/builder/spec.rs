//! Builder plan for structs and functions.

use std::collections::BTreeSet;

use proc_macro2::Span;
use quote::format_ident;
use syn::spanned::Spanned;
use syn::{
    DeriveInput, Error, Expr, Field, Generics, Ident, Path, Result, Type, Visibility, parse_str,
};

use crate::attr::{
    DefaultFallback, DeriveTarget, FieldOptions, StructOptions, first_doc_line, named_fields,
    raw_stem,
};
use crate::case::{to_pascal_case, to_snake_case};
use crate::defaults::MacroDefaults;
use crate::setter::{SetterStrategy, resolve_setter_strategy};

/// Rule used for one field when `build()` runs.
pub(crate) enum FieldRequirement {
    /// Must be set before `build()`.
    Required,
    /// `Option<T>` defaults to `None`.
    OptionNone,
    /// `bool` flag defaults to `false`.
    BoolFalse,
    /// Uses `Default::default()` when unset.
    TraitDefault,
    /// Runs an expr when unset.
    DefaultExpr(Box<Expr>),
}

/// Plan for one field on a builder.
pub(crate) struct BuilderFieldSpec<'a> {
    pub(crate) ident: &'a Ident,
    pub(crate) stem: String,
    pub(crate) slot_ident: Ident,
    pub(crate) setter_state_ident: Ident,
    pub(crate) ty: &'a Type,
    pub(crate) vis: Visibility,
    pub(crate) doc_hint: Option<String>,
    pub(crate) overwritable: bool,
    pub(crate) setter: SetterStrategy<'a>,
    pub(crate) requirement: FieldRequirement,
}

impl BuilderFieldSpec<'_> {
    pub(crate) fn is_required(&self) -> bool {
        matches!(self.requirement, FieldRequirement::Required)
    }

    pub(crate) fn is_skipped(&self) -> bool {
        matches!(self.setter, SetterStrategy::Skip)
    }
}

/// Full plan for one builder.
pub(crate) struct BuilderSpec<'a> {
    pub(crate) target_name: &'a Ident,
    pub(crate) builder_name: Ident,
    pub(crate) state_mod: Ident,
    pub(crate) start_fn: Ident,
    pub(crate) finish_fn: Ident,
    pub(crate) to_builder_fn: Option<Ident>,
    pub(crate) vis: Visibility,
    pub(crate) generics: &'a Generics,
    pub(crate) crate_path: Path,
    pub(crate) fields: Vec<BuilderFieldSpec<'a>>,
}

impl<'a> BuilderSpec<'a> {
    pub(crate) fn from_derive(parsed: &'a DeriveInput) -> Result<Self> {
        let struct_opts = StructOptions::parse(&parsed.attrs, DeriveTarget::Builder)?;
        let raw_fields = named_fields(parsed, "Builder")?;
        let naming = &MacroDefaults::get().naming;
        let span = parsed.ident.span();

        let vis = struct_opts
            .vis
            .clone()
            .unwrap_or_else(|| parsed.vis.clone());
        let builder_name = struct_opts.builder_name.clone().unwrap_or_else(|| {
            format_ident!("{}{}", parsed.ident, naming.builder_suffix, span = span)
        });
        let state_mod = struct_opts.state_mod.clone().unwrap_or_else(|| {
            let snake = to_snake_case(&raw_stem(&parsed.ident));
            format_ident!("{snake}{}", naming.state_mod_suffix, span = span)
        });
        let start_fn = struct_opts
            .start_fn
            .clone()
            .unwrap_or_else(|| Ident::new(&naming.start_fn, span));
        let finish_fn = struct_opts
            .finish_fn
            .clone()
            .unwrap_or_else(|| Ident::new(&naming.finish_fn, span));
        let to_builder_fn = (!struct_opts.no_to_builder).then(|| {
            struct_opts
                .to_builder_fn
                .clone()
                .unwrap_or_else(|| Ident::new(&naming.to_builder_fn, span))
        });
        let crate_path = match struct_opts.crate_path.clone() {
            Some(path) => path,
            None => parse_str(&naming.crate_path).map_err(|err| {
                Error::new(
                    span,
                    format!("invalid default crate path in defaults.toml: {err}"),
                )
            })?,
        };

        let mut seen_slots = BTreeSet::new();
        let mut fields = Vec::with_capacity(raw_fields.len());
        for field in raw_fields {
            let spec = build_field_spec(field, &struct_opts, &vis, &mut seen_slots)?;
            fields.push(spec);
        }

        Ok(Self {
            target_name: &parsed.ident,
            builder_name,
            state_mod,
            start_fn,
            finish_fn,
            to_builder_fn,
            vis,
            generics: &parsed.generics,
            crate_path,
            fields,
        })
    }
}

fn build_field_spec<'a>(
    field: &'a Field,
    struct_opts: &StructOptions,
    default_vis: &Visibility,
    seen_slots: &mut BTreeSet<String>,
) -> Result<BuilderFieldSpec<'a>> {
    let Some(ident) = field.ident.as_ref() else {
        return Err(Error::new(field.span(), "expected a named struct field"));
    };
    let field_opts = FieldOptions::parse(&field.attrs, DeriveTarget::Builder)?;
    let stem = field_opts
        .rename
        .as_ref()
        .map_or_else(|| raw_stem(ident), |(name, _)| name.clone());
    let slot_name = unique_slot_name(&raw_stem(ident), seen_slots, ident.span())?;
    let slot_ident = Ident::new(&slot_name, ident.span());
    let setter_state_ident = format_ident!("Set{slot_name}", span = ident.span());
    let vis = field_opts
        .vis
        .as_ref()
        .map_or_else(|| default_vis.clone(), |(vis, _)| vis.clone());
    let overwritable = struct_opts.overwritable || field_opts.overwritable.is_some();
    let setter = resolve_setter_strategy(&field.ty, struct_opts, &field_opts)?;
    let requirement = resolve_requirement(&setter, field_opts.default.as_ref());

    Ok(BuilderFieldSpec {
        ident,
        stem,
        slot_ident,
        setter_state_ident,
        ty: &field.ty,
        vis,
        doc_hint: first_doc_line(&field.attrs),
        overwritable,
        setter,
        requirement,
    })
}

pub(crate) fn unique_slot_name(
    raw_field: &str,
    seen: &mut BTreeSet<String>,
    span: Span,
) -> Result<String> {
    let base = to_pascal_case(raw_field);
    let candidate = if base.is_empty() || base.chars().next().is_some_and(|ch| ch.is_ascii_digit())
    {
        format!("Field{base}")
    } else {
        base
    };
    if !seen.insert(candidate.clone()) {
        return Err(Error::new(
            span,
            format!("builder state slot `{candidate}` collides with another field"),
        ));
    }
    Ok(candidate)
}

pub(crate) fn resolve_requirement(
    setter: &SetterStrategy<'_>,
    default_opt: Option<&(DefaultFallback, Span)>,
) -> FieldRequirement {
    match default_opt {
        Some((DefaultFallback::TraitDefault, _)) => return FieldRequirement::TraitDefault,
        Some((DefaultFallback::Expr(expr), _)) => {
            return FieldRequirement::DefaultExpr(expr.clone());
        }
        None => {}
    }
    match setter {
        SetterStrategy::Skip => FieldRequirement::TraitDefault,
        SetterStrategy::Flag => FieldRequirement::BoolFalse,
        SetterStrategy::Optional {
            inner: _,
            conversion: _,
        }
        | SetterStrategy::NestedOption(_) => FieldRequirement::OptionNone,
        SetterStrategy::Nested(_)
        | SetterStrategy::Iter { mode: _, shape: _ }
        | SetterStrategy::CustomWith(_)
        | SetterStrategy::Direct {
            ty: _,
            conversion: _,
        } => FieldRequirement::Required,
    }
}
