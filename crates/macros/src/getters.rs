//! Code generation for `#[derive(bok::Getters)]`.

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::{DeriveInput, Error, Field, Result, Visibility, parse2};

use crate::attr::{
    DeriveTarget, FieldOptions, MutPolicy, PrefixPolicy, StructOptions, affixed_ident, cfg_attrs,
    deprecated_attrs, doc_paragraph, expect_deprecated_attr, field_docs, named_fields, raw_stem,
};
use crate::classify::view::{ValueAccess, render_direct_view, resolve_getter_view};
use crate::config::CrateConfig;
use crate::defaults::naming;
use crate::error::{MacroError, combine_error};

/// Expands `#[derive(Getters)]` for a named-field struct.
pub(crate) fn expand(input: TokenStream) -> Result<TokenStream> {
    let parsed: DeriveInput = parse2(input)?;
    let config = CrateConfig::for_current_crate(parsed.ident.span())?;
    expand_with_config(&parsed, &config)
}

/// Expands `#[derive(Getters)]` with an explicit [`CrateConfig`].
pub(crate) fn expand_with_config(
    parsed: &DeriveInput,
    config: &CrateConfig,
) -> Result<TokenStream> {
    let struct_opts = StructOptions::parse(&parsed.attrs, DeriveTarget::Getters, config)?;
    let fields = named_fields(parsed, "Getters")?;
    let struct_deprecated = deprecated_attrs(&parsed.attrs);

    let mut methods = Vec::with_capacity(fields.len());
    let mut errors: Option<Error> = None;
    for field in fields {
        match FieldOptions::parse(&field.attrs, DeriveTarget::Getters).and_then(|field_opts| {
            expand_field(
                field,
                &struct_opts,
                &field_opts,
                &parsed.vis,
                &config.copy_idents,
            )
        }) {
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

fn expand_field(
    field: &Field,
    struct_opts: &StructOptions,
    field_opts: &FieldOptions,
    struct_vis: &Visibility,
    extra_copy: &BTreeSet<String>,
) -> Result<TokenStream> {
    if field_opts.skip.is_set() {
        return Ok(TokenStream::new());
    }
    let Some(ident) = field.ident.as_ref() else {
        return Err(MacroError::InvalidUsage {
            message: String::from("expected a named struct field"),
            help: None,
            span: field.span(),
        }
        .into());
    };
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
        .resolve(naming::GETTERS_PREFIX);
    let field_suffix = field_opts.suffix.get().unwrap_or(&PrefixPolicy::Default);
    let suffix = field_suffix.layer_over(&struct_opts.suffix).resolve("");
    let doc_lines = doc_paragraph(&field.attrs);
    let field_cfg = cfg_attrs(&field.attrs);
    let field_deprecated = deprecated_attrs(&field.attrs);

    let mode = field_opts
        .getter_return
        .unwrap_or(struct_opts.getter_return);
    let view = resolve_getter_view(&field.ty, mode, extra_copy);
    let method = affixed_ident(prefix, &stem, suffix, ident.span())?;
    let docs = field_docs(&stem, &doc_lines, "Returns", "");
    let (ret_ty, body, is_const) = render_direct_view(&view, ValueAccess::SelfField(ident));
    let const_kw = if is_const {
        quote! { const }
    } else {
        TokenStream::new()
    };
    let getter = quote! {
        #(#[doc = #docs])*
        #(#field_cfg)*
        #(#field_deprecated)*
        #[must_use]
        #vis #const_kw fn #method(&self) -> #ret_ty {
            #body
        }
    };

    let mut_policy = field_opts.mut_policy.unwrap_or(struct_opts.mut_policy);
    let mut_getter = match mut_policy {
        MutPolicy::ReadOnly => TokenStream::new(),
        MutPolicy::WithMut => {
            let mut_name = format_ident!(
                "{prefix}{stem}{suffix}{}",
                naming::MUT_SUFFIX,
                span = ident.span()
            );
            let mut_docs = field_docs(&stem, &doc_lines, "Returns a mutable reference to", "");
            let ty = &field.ty;
            quote! {
                #(#[doc = #mut_docs])*
                #(#field_cfg)*
                #(#field_deprecated)*
                #[must_use]
                #vis const fn #mut_name(&mut self) -> &mut #ty {
                    &mut self.#ident
                }
            }
        }
    };

    Ok(quote! {
        #getter
        #mut_getter
    })
}
