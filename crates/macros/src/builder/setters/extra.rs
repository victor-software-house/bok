//! Builder setters for `try_into`, `from_str`, `clone`, `map`, and `each`.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Ident, Result, Type};

use super::build_struct_transition;
use crate::attr::{FieldConv, field_docs, prefixed_ident};
use crate::builder::spec::{BuilderFieldSpec, BuilderSpec};
use crate::defaults::naming;
use crate::setter::{accum_params_and_stmt, conv_emission};

pub(super) fn emit_conv_setter(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
    conv: &FieldConv,
    ty: &Type,
    return_ty: &TokenStream,
    method_where: &TokenStream,
) -> Result<TokenStream> {
    let vis = &field.vis;
    let cfg = &field.cfg_attrs;
    let deprecated = &field.deprecated_attrs;
    let prefix = field.effective_prefix(&spec.setter_prefix);
    let method = prefixed_ident(prefix, &field.stem, field.ident.span())?;
    let docs = field_docs(
        &field.stem,
        &field.doc_lines,
        "Sets",
        "using its custom conversion",
    );
    let emission = conv_emission(conv, ty)?;
    let extra_generics = emission.extra_generics;
    let params = emission.params;
    let assign_expr = emission.value_expr;

    Ok(emission.fallible_err.map_or_else(
        || {
            let body = build_struct_transition(spec, field, &assign_expr);
            quote! {
                #(#[doc = #docs])*
                #(#cfg)*
                #(#deprecated)*
                #[must_use]
                #vis fn #method #extra_generics(self, #(#params),*) -> #return_ty #method_where {
                    #body
                }
            }
        },
        |err_ty| {
            let body = build_struct_transition(spec, field, &quote! { __bok_val });
            quote! {
                #(#[doc = #docs])*
                #(#cfg)*
                #(#deprecated)*
                #vis fn #method #extra_generics(self, #(#params),*) -> ::core::result::Result<#return_ty, #err_ty> #method_where {
                    let __bok_val = #assign_expr;
                    ::core::result::Result::Ok(#body)
                }
            }
        },
    ))
}

pub(super) fn emit_conv_option_setters(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
    conv: &FieldConv,
    inner: &Type,
    return_ty: &TokenStream,
    method_where: &TokenStream,
) -> Result<TokenStream> {
    let vis = &field.vis;
    let cfg = &field.cfg_attrs;
    let deprecated = &field.deprecated_attrs;
    let prefix = field.effective_prefix(&spec.setter_prefix);
    let set_method = prefixed_ident(prefix, &field.stem, field.ident.span())?;
    let clear_method = format_ident!(
        "{}{}",
        naming::CLEAR_PREFIX,
        field.stem,
        span = field.ident.span()
    );
    let maybe_method = format_ident!(
        "{}{}",
        naming::MAYBE_PREFIX,
        field.stem,
        span = field.ident.span()
    );
    let set_docs = field_docs(
        &field.stem,
        &field.doc_lines,
        "Sets",
        "to `Some(...)` using its custom conversion",
    );
    let clear_docs = field_docs(&field.stem, &field.doc_lines, "Clears", "to `None`");
    let maybe_docs = field_docs(&field.stem, &field.doc_lines, "Sets", "from an `Option`");
    let emission = conv_emission(conv, inner)?;
    let extra_generics = emission.extra_generics;
    let params = emission.params;
    let assign_expr = emission.value_expr;

    let set_fn = emission.fallible_err.map_or_else(
        || {
            let body = build_struct_transition(
                spec,
                field,
                &quote! { ::core::option::Option::Some(#assign_expr) },
            );
            quote! {
                #(#[doc = #set_docs])*
                #(#cfg)*
                #(#deprecated)*
                #[must_use]
                #vis fn #set_method #extra_generics(self, #(#params),*) -> #return_ty #method_where {
                    #body
                }
            }
        },
        |err_ty| {
            let body = build_struct_transition(
                spec,
                field,
                &quote! { ::core::option::Option::Some(__bok_val) },
            );
            quote! {
                #(#[doc = #set_docs])*
                #(#cfg)*
                #(#deprecated)*
                #vis fn #set_method #extra_generics(self, #(#params),*) -> ::core::result::Result<#return_ty, #err_ty> #method_where {
                    let __bok_val = #assign_expr;
                    ::core::result::Result::Ok(#body)
                }
            }
        },
    );
    let clear_body = build_struct_transition(spec, field, &quote! { ::core::option::Option::None });
    let maybe_body = build_struct_transition(spec, field, &quote! { value });

    Ok(quote! {
        #set_fn

        #(#[doc = #clear_docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis fn #clear_method(self) -> #return_ty #method_where {
            #clear_body
        }

        #(#[doc = #maybe_docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis fn #maybe_method(self, value: ::core::option::Option<#inner>) -> #return_ty #method_where {
            #maybe_body
        }
    })
}

pub(super) fn emit_builder_accumulators(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
    state: &Ident,
    return_ty: &TokenStream,
) -> Result<TokenStream> {
    if field.accumulators.is_empty() {
        return Ok(TokenStream::new());
    }
    let vis = &field.vis;
    let cfg = &field.cfg_attrs;
    let deprecated = &field.deprecated_attrs;
    let ty = &field.ty;
    let storage = &field.storage_ident;
    let slot = &field.slot_ident;
    let crate_path = &spec.crate_path;
    let target = quote! { __bok_acc };
    let body = build_struct_transition(spec, field, &target);
    let mut out = TokenStream::new();

    for accum in &field.accumulators {
        let method = prefixed_ident("", &accum.method, accum.span)?;
        let docs = field_docs(&field.stem, &field.doc_lines, "Appends to", "");
        let into_policy = accum.into_override.unwrap_or(field.into_policy);
        let (params, stmt) = accum_params_and_stmt(ty, accum, into_policy, &target)?;
        out.extend(quote! {
            #(#[doc = #docs])*
            #(#cfg)*
            #(#deprecated)*
            #[must_use]
            #vis fn #method(self, #(#params),*) -> #return_ty
            where
                #ty: ::core::default::Default,
            {
                let mut __bok_acc: #ty = ::core::option::Option::unwrap_or_default(
                    <#state::#slot as #crate_path::state::FieldSlot>::into_option(self.#storage),
                );
                #stmt
                #body
            }
        });
    }
    Ok(out)
}
