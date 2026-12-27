//! Code generation for `#[derive(bok::With)]`.

mod extra;
#[cfg(test)]
mod tests;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Attribute, DeriveInput, Error, Field, Ident, Result, Type, Visibility, parse2};

use self::extra::{emit_accumulators, emit_conv, emit_conv_option};
use crate::attr::{
    ConstMode, DeriveTarget, FieldOptions, IntoPolicy, PrefixPolicy, SelectedField, StructOptions,
    cfg_attrs, deprecated_attrs, doc_paragraph, expect_deprecated_attr, field_docs, named_fields,
    prefixed_ident, raw_stem,
};
use crate::classify::{CollectionShape, is_known_heap_owned};
use crate::config::CrateConfig;
use crate::defaults::naming;
use crate::error::{MacroError, combine_error};
use crate::setter::{
    Conversion, SetterStrategy, direct_param_and_expr, effective_const_mode,
    iter_param_and_collect, option_params_and_exprs, resolve_field_policy, resolve_setter_strategy,
};

/// Expands `#[derive(With)]` for a named-field struct.
pub(crate) fn expand(input: TokenStream) -> Result<TokenStream> {
    let parsed: DeriveInput = parse2(input)?;
    let config = CrateConfig::for_current_crate(parsed.ident.span())?;
    expand_with_config(&parsed, &config)
}

/// Expands `#[derive(With)]` with an explicit [`CrateConfig`].
pub(crate) fn expand_with_config(
    parsed: &DeriveInput,
    config: &CrateConfig,
) -> Result<TokenStream> {
    let struct_opts = StructOptions::parse(&parsed.attrs, DeriveTarget::With, config)?;
    let fields = named_fields(parsed, "With")?;
    let selected = struct_opts.selection.select_fields(
        &fields,
        "with",
        |field| FieldOptions::parse(&field.attrs, DeriveTarget::With),
        FieldOptions::mark_state,
    )?;
    let struct_deprecated = deprecated_attrs(&parsed.attrs);

    let mut methods = Vec::with_capacity(selected.len());
    let mut errors: Option<Error> = None;
    for SelectedField {
        field,
        ident,
        opts,
        inclusion: _,
    } in selected
        .into_iter()
        .filter(|entry| entry.inclusion.is_included())
    {
        match expand_field(field, ident, &struct_opts, &opts, &parsed.vis) {
            Ok(tokens) => methods.push(tokens),
            Err(err) => combine_error(&mut errors, err),
        }
    }
    if let Some(err) = errors {
        return Err(err);
    }

    let name = &parsed.ident;
    let (impl_generics, ty_generics, where_clause) = parsed.generics.split_for_impl();
    let expect_dep = expect_deprecated_attr(&struct_deprecated);
    let dep_track = config.dep_track();

    Ok(quote! {
        #dep_track
        #expect_dep
        impl #impl_generics #name #ty_generics #where_clause {
            #(#methods)*
        }
    })
}

pub(super) struct FieldContext<'a> {
    pub(super) ident: &'a Ident,
    pub(super) ty: &'a Type,
    pub(super) stem: String,
    pub(super) vis: &'a Visibility,
    pub(super) prefix: &'a str,
    pub(super) const_kw: TokenStream,
    pub(super) doc_lines: Vec<String>,
    pub(super) cfg: Vec<Attribute>,
    pub(super) deprecated: Vec<Attribute>,
}

fn expand_field(
    field: &Field,
    ident: &Ident,
    struct_opts: &StructOptions,
    field_opts: &FieldOptions,
    struct_vis: &Visibility,
) -> Result<TokenStream> {
    let vis = field_opts
        .vis
        .get()
        .or(struct_opts.vis.as_ref())
        .unwrap_or(struct_vis);
    let stem = field_opts
        .rename
        .get()
        .cloned()
        .unwrap_or_else(|| raw_stem(ident));
    let field_prefix = field_opts.prefix.get().unwrap_or(&PrefixPolicy::Default);
    let prefix = field_prefix
        .layer_over(&struct_opts.prefix)
        .resolve(naming::WITH_PREFIX);
    let const_mode = effective_const_mode(struct_opts, field_opts);
    let const_kw = if const_mode.is_const() {
        quote! { const }
    } else {
        TokenStream::new()
    };
    let ctx = FieldContext {
        ident,
        ty: &field.ty,
        stem,
        vis,
        prefix,
        const_kw,
        doc_lines: doc_paragraph(&field.attrs),
        cfg: cfg_attrs(&field.attrs),
        deprecated: deprecated_attrs(&field.attrs),
    };
    let policy = resolve_field_policy(&field.ty, struct_opts, field_opts);
    let strategy = resolve_setter_strategy(&field.ty, struct_opts, field_opts)?;
    let accums = if matches!(strategy, SetterStrategy::Skip) {
        TokenStream::new()
    } else {
        emit_accumulators(&ctx, &field_opts.accumulators, policy.into, const_mode)?
    };
    let main = emit_strategy(&ctx, &strategy, const_mode)?;
    Ok(quote! {
        #main
        #accums
    })
}

fn emit_strategy(
    ctx: &FieldContext<'_>,
    strategy: &SetterStrategy,
    const_mode: ConstMode,
) -> Result<TokenStream> {
    match strategy {
        SetterStrategy::Skip => Ok(TokenStream::new()),
        SetterStrategy::Flag => emit_flag(ctx),
        SetterStrategy::Nested(ty) => {
            reject_const(const_mode, ctx.ident, "nested closure")?;
            emit_nested(ctx, ty)
        }
        SetterStrategy::NestedOption(inner) => {
            reject_const(const_mode, ctx.ident, "nested option closure")?;
            emit_nested_option(ctx, inner)
        }
        SetterStrategy::Iter { into, shape } => {
            reject_const(const_mode, ctx.ident, "`iter`")?;
            emit_iter(ctx, *into, shape)
        }
        SetterStrategy::Conv { conv, ty } => {
            reject_const(const_mode, ctx.ident, "`try_into`/`from_str`/`clone`/`map`")?;
            emit_conv(ctx, conv, ty)
        }
        SetterStrategy::ConvOption { conv, inner } => {
            reject_const(const_mode, ctx.ident, "`try_into`/`from_str`/`clone`/`map`")?;
            emit_conv_option(ctx, conv, inner)
        }
        SetterStrategy::Optional { inner, conversion } => {
            if const_mode.is_const() {
                if matches!(conversion, Conversion::Into) {
                    reject_const(ConstMode::Const, ctx.ident, "`into`")?;
                }
                if is_known_heap_owned(inner) {
                    reject_const(ConstMode::Const, ctx.ident, "heap-owning field")?;
                }
            }
            emit_option(ctx, inner, *conversion)
        }
        SetterStrategy::Direct { ty, conversion } => {
            if const_mode.is_const() {
                if matches!(conversion, Conversion::Into) {
                    reject_const(ConstMode::Const, ctx.ident, "`into`")?;
                }
                if is_known_heap_owned(ty) {
                    reject_const(ConstMode::Const, ctx.ident, "heap-owning field")?;
                }
            }
            emit_direct(ctx, ty, *conversion)
        }
    }
}

pub(super) fn reject_const(const_mode: ConstMode, ident: &Ident, label: &str) -> Result<()> {
    if const_mode.is_const() {
        return Err(MacroError::InvalidUsage {
            message: format!("`#[bok(const)]` does not support {label} setters on `{ident}`"),
            help: None,
            span: ident.span(),
        }
        .into());
    }
    Ok(())
}

fn emit_flag(ctx: &FieldContext<'_>) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let cfg = &ctx.cfg;
    let deprecated = &ctx.deprecated;
    let const_kw = &ctx.const_kw;
    let enable_name = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let disable_name = format_ident!("{}{}", naming::CLEAR_PREFIX, ctx.stem, span = field.span());
    let enable_docs = docs_for(ctx, "Sets", "to `true`");
    let disable_docs = docs_for(ctx, "Sets", "to `false`");

    Ok(quote! {
        #(#[doc = #enable_docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis #const_kw fn #enable_name(mut self) -> Self {
            self.#field = true;
            self
        }

        #(#[doc = #disable_docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis #const_kw fn #disable_name(mut self) -> Self {
            self.#field = false;
            self
        }
    })
}

fn emit_nested(ctx: &FieldContext<'_>, ty: &Type) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let cfg = &ctx.cfg;
    let deprecated = &ctx.deprecated;
    let method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let docs = docs_for(ctx, "Transforms", "in place via a closure");

    Ok(quote! {
        #(#[doc = #docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis fn #method(mut self, update: impl ::core::ops::FnOnce(#ty) -> #ty) -> Self {
            self.#field = update(self.#field);
            self
        }
    })
}

fn emit_nested_option(ctx: &FieldContext<'_>, inner: &Type) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let cfg = &ctx.cfg;
    let deprecated = &ctx.deprecated;
    let method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let clear_method = format_ident!("{}{}", naming::CLEAR_PREFIX, ctx.stem, span = field.span());
    let docs = docs_for(
        ctx,
        "Transforms",
        "via a closure, initializing from `Default` when absent",
    );
    let clear_docs = docs_for(ctx, "Clears", "to `None`");

    Ok(quote! {
        #(#[doc = #docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis fn #method(mut self, update: impl ::core::ops::FnOnce(#inner) -> #inner) -> Self
        where
            #inner: ::core::default::Default,
        {
            let current = ::core::option::Option::unwrap_or_default(self.#field);
            self.#field = ::core::option::Option::Some(update(current));
            self
        }

        #(#[doc = #clear_docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis fn #clear_method(mut self) -> Self {
            self.#field = ::core::option::Option::None;
            self
        }
    })
}

fn emit_iter(
    ctx: &FieldContext<'_>,
    into: IntoPolicy,
    shape: &CollectionShape,
) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let cfg = &ctx.cfg;
    let deprecated = &ctx.deprecated;
    let method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let docs = docs_for(ctx, "Replaces", "from an iterator");
    let (param_ty, collect_expr) = iter_param_and_collect(into, shape);

    Ok(quote! {
        #(#[doc = #docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis fn #method(mut self, items: #param_ty) -> Self {
            self.#field = #collect_expr;
            self
        }
    })
}

fn emit_option(
    ctx: &FieldContext<'_>,
    inner: &Type,
    conversion: Conversion,
) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let cfg = &ctx.cfg;
    let deprecated = &ctx.deprecated;
    let const_kw = &ctx.const_kw;
    let set_method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let clear_method = format_ident!("{}{}", naming::CLEAR_PREFIX, ctx.stem, span = field.span());
    let maybe_method = format_ident!("{}{}", naming::MAYBE_PREFIX, ctx.stem, span = field.span());
    let set_docs = docs_for(ctx, "Sets", "to `Some(...)`");
    let clear_docs = docs_for(ctx, "Clears", "to `None`");
    let maybe_docs = docs_for(ctx, "Sets", "from an `Option`");
    let (param_ty, set_expr, maybe_param_ty, maybe_expr) =
        option_params_and_exprs(inner, conversion);

    Ok(quote! {
        #(#[doc = #set_docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis #const_kw fn #set_method(mut self, value: #param_ty) -> Self {
            self.#field = #set_expr;
            self
        }

        #(#[doc = #clear_docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis #const_kw fn #clear_method(mut self) -> Self {
            self.#field = ::core::option::Option::None;
            self
        }

        #(#[doc = #maybe_docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis #const_kw fn #maybe_method(mut self, value: #maybe_param_ty) -> Self {
            self.#field = #maybe_expr;
            self
        }
    })
}

fn emit_direct(ctx: &FieldContext<'_>, ty: &Type, conversion: Conversion) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let cfg = &ctx.cfg;
    let deprecated = &ctx.deprecated;
    let const_kw = &ctx.const_kw;
    let method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let docs = docs_for(ctx, "Returns `self` with", "updated");
    let (param_ty, value_expr) = direct_param_and_expr(ty, conversion);

    Ok(quote! {
        #(#[doc = #docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis #const_kw fn #method(mut self, value: #param_ty) -> Self {
            self.#field = #value_expr;
            self
        }
    })
}

pub(super) fn docs_for(ctx: &FieldContext<'_>, verb: &str, tail: &str) -> Vec<String> {
    field_docs(&ctx.stem, &ctx.doc_lines, verb, tail)
}
