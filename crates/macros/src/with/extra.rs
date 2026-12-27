//! `With` methods for `try_into`, `from_str`, `clone`, `map`, and `each`.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Result, Type};

use super::{FieldContext, docs_for, reject_const};
use crate::attr::{ConstMode, EachSpec, FieldConv, IntoPolicy, field_docs, prefixed_ident};
use crate::defaults::naming;
use crate::setter::{accum_params_and_stmt, conv_emission};

pub(super) fn emit_conv(
    ctx: &FieldContext<'_>,
    conv: &FieldConv,
    ty: &Type,
) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let cfg = &ctx.cfg;
    let deprecated = &ctx.deprecated;
    let method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let docs = docs_for(ctx, "Updates", "using its custom conversion");
    let emission = conv_emission(conv, ty)?;
    let extra_generics = emission.extra_generics;
    let params = emission.params;
    let value_expr = emission.value_expr;

    Ok(emission.fallible_err.map_or_else(
        || {
            quote! {
                #(#[doc = #docs])*
                #(#cfg)*
                #(#deprecated)*
                #[must_use]
                #vis fn #method #extra_generics(mut self, #(#params),*) -> Self {
                    self.#field = #value_expr;
                    self
                }
            }
        },
        |err_ty| {
            quote! {
                #(#[doc = #docs])*
                #(#cfg)*
                #(#deprecated)*
                #vis fn #method #extra_generics(mut self, #(#params),*) -> ::core::result::Result<Self, #err_ty> {
                    self.#field = #value_expr;
                    ::core::result::Result::Ok(self)
                }
            }
        },
    ))
}

pub(super) fn emit_conv_option(
    ctx: &FieldContext<'_>,
    conv: &FieldConv,
    inner: &Type,
) -> Result<TokenStream> {
    let field = ctx.ident;
    let vis = ctx.vis;
    let cfg = &ctx.cfg;
    let deprecated = &ctx.deprecated;
    let set_method = prefixed_ident(ctx.prefix, &ctx.stem, field.span())?;
    let clear_method = format_ident!("{}{}", naming::CLEAR_PREFIX, ctx.stem, span = field.span());
    let maybe_method = format_ident!("{}{}", naming::MAYBE_PREFIX, ctx.stem, span = field.span());
    let set_docs = docs_for(ctx, "Sets", "to `Some(...)` using its custom conversion");
    let clear_docs = docs_for(ctx, "Clears", "to `None`");
    let maybe_docs = docs_for(ctx, "Sets", "from an `Option`");
    let emission = conv_emission(conv, inner)?;
    let extra_generics = emission.extra_generics;
    let params = emission.params;
    let value_expr = emission.value_expr;

    let set_fn = emission.fallible_err.map_or_else(
        || {
            quote! {
                #(#[doc = #set_docs])*
                #(#cfg)*
                #(#deprecated)*
                #[must_use]
                #vis fn #set_method #extra_generics(mut self, #(#params),*) -> Self {
                    self.#field = ::core::option::Option::Some(#value_expr);
                    self
                }
            }
        },
        |err_ty| {
            quote! {
                #(#[doc = #set_docs])*
                #(#cfg)*
                #(#deprecated)*
                #vis fn #set_method #extra_generics(mut self, #(#params),*) -> ::core::result::Result<Self, #err_ty> {
                    self.#field = ::core::option::Option::Some(#value_expr);
                    ::core::result::Result::Ok(self)
                }
            }
        },
    );

    Ok(quote! {
        #set_fn

        #(#[doc = #clear_docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis fn #clear_method(mut self) -> Self {
            self.#field = ::core::option::Option::None;
            self
        }

        #(#[doc = #maybe_docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis fn #maybe_method(mut self, value: ::core::option::Option<#inner>) -> Self {
            self.#field = value;
            self
        }
    })
}

pub(super) fn emit_accumulators(
    ctx: &FieldContext<'_>,
    specs: &[EachSpec],
    into_policy: IntoPolicy,
    const_mode: ConstMode,
) -> Result<TokenStream> {
    if specs.is_empty() {
        return Ok(TokenStream::new());
    }
    reject_const(const_mode, ctx.ident, "`each` accumulator")?;
    let field = ctx.ident;
    let vis = ctx.vis;
    let cfg = &ctx.cfg;
    let deprecated = &ctx.deprecated;
    let target = quote! { self.#field };
    let mut out = TokenStream::new();

    for spec in specs {
        let method = prefixed_ident("", &spec.method, spec.span)?;
        let docs = field_docs(&ctx.stem, &ctx.doc_lines, "Appends to", "");
        let effective_into = spec.into_override.unwrap_or(into_policy);
        let (params, stmt) = accum_params_and_stmt(ctx.ty, spec, effective_into, &target)?;
        out.extend(quote! {
            #(#[doc = #docs])*
            #(#cfg)*
            #(#deprecated)*
            #[must_use]
            #vis fn #method(mut self, #(#params),*) -> Self {
                #stmt
                self
            }
        });
    }
    Ok(out)
}
