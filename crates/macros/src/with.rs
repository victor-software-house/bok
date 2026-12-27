//! Code generation for `#[derive(bok::With)]`.

#[cfg(test)]
mod tests;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::{
    Attribute, DeriveInput, Error, ExprClosure, Field, Ident, Result, Type, Visibility, parse2,
};

use crate::attr::{
    DeriveTarget, FieldOptions, IterMode, StructOptions, combine_error, deprecated_attrs,
    doc_paragraph, field_docs, named_fields, prefixed_ident, raw_stem,
};
use crate::classify::CollectionShape;
use crate::defaults::MacroDefaults;
use crate::setter::{
    Conversion, SetterStrategy, custom_with_params_and_expr, direct_param_and_expr,
    iter_param_and_collect, option_params_and_exprs, resolve_setter_strategy,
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

    Ok(quote! {
        #(#struct_deprecated)*
        impl #impl_generics #name #ty_generics #where_clause {
            #(#methods)*
        }
    })
}

struct FieldContext<'a> {
    ident: &'a Ident,
    stem: String,
    vis: &'a Visibility,
    prefix: &'a str,
    doc_lines: Vec<String>,
    deprecated: Vec<Attribute>,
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
    let ctx = FieldContext {
        ident,
        stem,
        vis,
        prefix: struct_opts.prefix.resolve(default_prefix),
        doc_lines: doc_paragraph(&field.attrs),
        deprecated: deprecated_attrs(&field.attrs),
    };
    let strategy = resolve_setter_strategy(&field.ty, struct_opts, field_opts)?;
    emit_strategy(&ctx, &strategy)
}

fn emit_strategy(ctx: &FieldContext<'_>, strategy: &SetterStrategy) -> Result<TokenStream> {
    match strategy {
        SetterStrategy::Skip => Ok(TokenStream::new()),
        SetterStrategy::Flag => emit_flag(ctx),
        SetterStrategy::Nested(ty) => emit_nested(ctx, ty),
        SetterStrategy::NestedOption(inner) => emit_nested_option(ctx, inner),
        SetterStrategy::Iter { mode, shape } => emit_iter(ctx, *mode, shape),
        SetterStrategy::CustomWith(closure) => emit_custom_with(ctx, closure),
        SetterStrategy::Optional { inner, conversion } => emit_option(ctx, inner, *conversion),
        SetterStrategy::Direct { ty, conversion } => emit_direct(ctx, ty, *conversion),
    }
}

fn emit_flag(ctx: &FieldContext<'_>) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let deprecated = &ctx.deprecated;
    let enable_name = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let clear_prefix = &MacroDefaults::get().naming.clear_prefix;
    let disable_name = format_ident!("{clear_prefix}{}", ctx.stem, span = field.span());
    let enable_docs = docs_for(ctx, "Sets", "to `true`");
    let disable_docs = docs_for(ctx, "Sets", "to `false`");

    Ok(quote! {
        #(#[doc = #enable_docs])*
        #(#deprecated)*
        #[must_use]
        #vis fn #enable_name(mut self) -> Self {
            self.#field = true;
            self
        }

        #(#[doc = #disable_docs])*
        #(#deprecated)*
        #[must_use]
        #vis fn #disable_name(mut self) -> Self {
            self.#field = false;
            self
        }
    })
}

fn emit_nested(ctx: &FieldContext<'_>, ty: &Type) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let deprecated = &ctx.deprecated;
    let method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let docs = docs_for(ctx, "Transforms", "in place via a closure");

    Ok(quote! {
        #(#[doc = #docs])*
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
    let deprecated = &ctx.deprecated;
    let method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let docs = docs_for(ctx, "Replaces", "from an iterator");
    let (param_ty, collect_expr) = iter_param_and_collect(mode, shape);

    Ok(quote! {
        #(#[doc = #docs])*
        #(#deprecated)*
        #[must_use]
        #vis fn #method(mut self, items: #param_ty) -> Self {
            self.#field = #collect_expr;
            self
        }
    })
}

fn emit_custom_with(ctx: &FieldContext<'_>, closure: &ExprClosure) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let deprecated = &ctx.deprecated;
    let method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let docs = docs_for(ctx, "Updates", "using its custom conversion");
    let (params, value_expr) = custom_with_params_and_expr(closure)?;

    Ok(quote! {
        #(#[doc = #docs])*
        #(#deprecated)*
        #[must_use]
        #vis fn #method(mut self, #(#params),*) -> Self {
            self.#field = #value_expr;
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
    let deprecated = &ctx.deprecated;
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
        #(#deprecated)*
        #[must_use]
        #vis fn #set_method(mut self, value: #param_ty) -> Self {
            self.#field = #set_expr;
            self
        }

        #(#[doc = #clear_docs])*
        #(#deprecated)*
        #[must_use]
        #vis fn #clear_method(mut self) -> Self {
            self.#field = ::core::option::Option::None;
            self
        }

        #(#[doc = #maybe_docs])*
        #(#deprecated)*
        #[must_use]
        #vis fn #maybe_method(mut self, value: #maybe_param_ty) -> Self {
            self.#field = #maybe_expr;
            self
        }
    })
}

fn emit_direct(ctx: &FieldContext<'_>, ty: &Type, conversion: Conversion) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let deprecated = &ctx.deprecated;
    let method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let docs = docs_for(ctx, "Returns `self` with", "updated");
    let (param_ty, value_expr) = direct_param_and_expr(ty, conversion);

    Ok(quote! {
        #(#[doc = #docs])*
        #(#deprecated)*
        #[must_use]
        #vis fn #method(mut self, value: #param_ty) -> Self {
            self.#field = #value_expr;
            self
        }
    })
}

fn docs_for(ctx: &FieldContext<'_>, verb: &str, tail: &str) -> Vec<String> {
    field_docs(&ctx.stem, &ctx.doc_lines, verb, tail)
}
