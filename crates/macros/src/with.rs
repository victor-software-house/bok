//! Code generation for `#[derive(bok::With)]`.

mod extra;
#[cfg(test)]
mod tests;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::{Attribute, DeriveInput, Error, Field, Ident, Result, Type, Visibility, parse2};

use self::extra::{emit_accumulators, emit_custom_with, emit_custom_with_option};
use crate::attr::{
    BoolSetterPolicy, ConstMode, DeriveTarget, FieldOptions, IterMode, StructOptions, cfg_attrs,
    combine_error, deprecated_attrs, doc_paragraph, field_docs, named_fields, prefixed_ident,
    raw_stem,
};
use crate::classify::{CollectionShape, is_known_heap_owned};
use crate::defaults::MacroDefaults;
use crate::setter::{
    Conversion, SetterStrategy, direct_param_and_expr, iter_param_and_collect,
    option_params_and_exprs, resolve_setter_strategy,
};

/// Expands `#[derive(With)]` for a named-field struct.
pub(crate) fn expand(input: TokenStream) -> Result<TokenStream> {
    let parsed: DeriveInput = parse2(input)?;
    let struct_opts = StructOptions::parse(&parsed.attrs, DeriveTarget::With)?;
    let fields = named_fields(&parsed, "With")?;
    let struct_deprecated = deprecated_attrs(&parsed.attrs);

    let mut methods = Vec::with_capacity(fields.len());
    let mut errors: Option<Error> = None;
    for field in fields {
        match FieldOptions::parse(&field.attrs, DeriveTarget::With)
            .and_then(|field_opts| expand_field(field, &struct_opts, &field_opts, &parsed.vis))
        {
            Ok(tokens) => methods.push(tokens),
            Err(err) => combine_error(&mut errors, err),
        }
    }
    if let Some(err) = errors {
        return Err(err);
    }

    let name = &parsed.ident;
    let (impl_generics, ty_generics, where_clause) = parsed.generics.split_for_impl();

    let expect_dep = (!struct_deprecated.is_empty())
        .then(|| quote! { #[expect(deprecated, reason = "generated impl for deprecated target")] });

    Ok(quote! {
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
    struct_opts: &StructOptions,
    field_opts: &FieldOptions,
    struct_vis: &Visibility,
) -> Result<TokenStream> {
    let Some(ident) = field.ident.as_ref() else {
        return Err(Error::new(field.span(), "expected a named struct field"));
    };
    let vis = field_opts
        .vis
        .as_ref()
        .map(|(vis, _)| vis)
        .or(struct_opts.vis.as_ref())
        .unwrap_or(struct_vis);
    let stem = field_opts
        .rename
        .as_ref()
        .map_or_else(|| raw_stem(ident), |(name, _)| name.clone());
    let default_prefix = MacroDefaults::get().naming.with_prefix.as_str();
    let const_kw = if struct_opts.const_mode.is_const() {
        quote! { const }
    } else {
        TokenStream::new()
    };
    let ctx = FieldContext {
        ident,
        ty: &field.ty,
        stem,
        vis,
        prefix: struct_opts.prefix.resolve(default_prefix),
        const_kw,
        doc_lines: doc_paragraph(&field.attrs),
        cfg: cfg_attrs(&field.attrs),
        deprecated: deprecated_attrs(&field.attrs),
    };
    let strategy = resolve_setter_strategy(&field.ty, struct_opts, field_opts)?;
    let accums = if matches!(strategy, SetterStrategy::Skip) {
        TokenStream::new()
    } else {
        emit_accumulators(&ctx, &field_opts.accumulators, struct_opts.const_mode)?
    };
    let main = emit_strategy(&ctx, &strategy, struct_opts.const_mode)?;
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
        SetterStrategy::Flag { bool_setter } => emit_flag(ctx, *bool_setter),
        SetterStrategy::Nested(ty) => {
            reject_const(const_mode, ctx.ident, "nested closure")?;
            emit_nested(ctx, ty)
        }
        SetterStrategy::NestedOption(inner) => {
            reject_const(const_mode, ctx.ident, "nested option closure")?;
            emit_nested_option(ctx, inner)
        }
        SetterStrategy::Iter { mode, shape } => {
            reject_const(const_mode, ctx.ident, "iterator")?;
            emit_iter(ctx, *mode, shape)
        }
        SetterStrategy::CustomWith { target, ty } => {
            reject_const(const_mode, ctx.ident, "custom `with = ...`")?;
            emit_custom_with(ctx, target, ty)
        }
        SetterStrategy::CustomWithOption { target, inner } => {
            reject_const(const_mode, ctx.ident, "custom `with = ...`")?;
            emit_custom_with_option(ctx, target, inner)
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
        return Err(Error::new(
            ident.span(),
            format!("`#[bok(const_fn)]` does not support {label} setters on `{ident}`"),
        ));
    }
    Ok(())
}

fn emit_flag(ctx: &FieldContext<'_>, bool_setter: BoolSetterPolicy) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let cfg = &ctx.cfg;
    let deprecated = &ctx.deprecated;
    let const_kw = &ctx.const_kw;
    let naming = &MacroDefaults::get().naming;
    let enable_name = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let disable_name = format_ident!("{}{}", naming.clear_prefix, ctx.stem, span = field.span());
    let set_name = format_ident!(
        "{}{}",
        naming.bool_setter_prefix,
        ctx.stem,
        span = field.span()
    );
    let enable_docs = docs_for(ctx, "Sets", "to `true`");
    let disable_docs = docs_for(ctx, "Sets", "to `false`");
    let set_docs = docs_for(ctx, "Sets", "to `value`");

    let runtime_setter =
        (bool_setter == BoolSetterPolicy::Emit && set_name != enable_name).then(|| {
            quote! {
                #(#[doc = #set_docs])*
                #(#cfg)*
                #(#deprecated)*
                #[must_use]
                #vis #const_kw fn #set_name(mut self, value: bool) -> Self {
                    self.#field = value;
                    self
                }
            }
        });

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

        #runtime_setter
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
    let clear_prefix = &MacroDefaults::get().naming.clear_prefix;
    let clear_method = format_ident!("{clear_prefix}{}", ctx.stem, span = field.span());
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
    mode: IterMode,
    shape: &CollectionShape,
) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let cfg = &ctx.cfg;
    let deprecated = &ctx.deprecated;
    let method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let docs = docs_for(ctx, "Replaces", "from an iterator");
    let (param_ty, collect_expr) = iter_param_and_collect(mode, shape);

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
    let naming = &MacroDefaults::get().naming;
    let set_method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let clear_method = format_ident!("{}{}", naming.clear_prefix, ctx.stem, span = field.span());
    let maybe_method = format_ident!("{}{}", naming.maybe_prefix, ctx.stem, span = field.span());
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
