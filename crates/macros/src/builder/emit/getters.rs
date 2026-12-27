//! Builder `#[bok(getter)]` readers emitted inside the builder's `impl` block.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote};
use syn::{Attribute, Ident, Result, Type, Visibility};

use super::super::spec::{BuilderFieldSpec, BuilderSpec};
use super::generics::SplitGenerics;
use crate::attr::{BuilderGetterConfig, GetterReturn, field_docs, prefixed_ident, raw_stem};
use crate::classify::{FieldShape, classify};
use crate::defaults::MacroDefaults;

/// Emits all requested builder getters for `start_fn`, `field`, and typestate
/// fields.
pub(super) fn emit_builder_getters(
    spec: &BuilderSpec,
    split: &SplitGenerics,
) -> Result<TokenStream> {
    let mut out = TokenStream::new();
    let getter_prefix = &MacroDefaults::get().naming.builder_getter_prefix;
    let ckw = if spec.const_mode.is_const() {
        quote! { const }
    } else {
        TokenStream::new()
    };

    for field in &spec.start_fn_fields {
        let Some(cfg) = &field.getter else {
            continue;
        };
        let vis = cfg.vis.as_ref().unwrap_or(&field.vis);
        let method = resolve_getter_ident(cfg, getter_prefix, &field.stem, field.ident.span())?;
        let docs = field_docs(&field.stem, &field.doc_lines, "Returns", "");
        out.extend(emit_direct_value_getter(
            vis,
            &method,
            &field.storage_ident,
            &field.ty,
            cfg.mode,
            &docs,
            &field.cfg_attrs,
            &field.deprecated_attrs,
            &ckw,
        ));
    }

    for field in &spec.direct_fields {
        let Some(cfg) = &field.getter else {
            continue;
        };
        let stem = raw_stem(&field.ident);
        let vis = cfg.vis.as_ref().unwrap_or(&field.vis);
        let method = resolve_getter_ident(cfg, getter_prefix, &stem, field.ident.span())?;
        let docs = field_docs(&stem, &field.doc_lines, "Returns", "");
        out.extend(emit_direct_value_getter(
            vis,
            &method,
            &field.ident,
            &field.ty,
            cfg.mode,
            &docs,
            &field.cfg_attrs,
            &field.deprecated_attrs,
            &ckw,
        ));
    }

    let st = split.state_ident();
    for field in &spec.fields {
        let Some(cfg) = &field.getter else {
            continue;
        };
        out.extend(emit_slot_getter(spec, field, cfg, st, getter_prefix)?);
    }

    Ok(out)
}

fn resolve_getter_ident(
    cfg: &BuilderGetterConfig,
    default_prefix: &str,
    stem: &str,
    span: Span,
) -> Result<Ident> {
    cfg.name.as_ref().map_or_else(
        || Ok(format_ident!("{default_prefix}{stem}", span = span)),
        |name| prefixed_ident("", name, span),
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal helper emitting a direct getter on a non-slot builder field"
)]
fn emit_direct_value_getter(
    vis: &Visibility,
    method: &Ident,
    field_ident: &Ident,
    ty: &Type,
    mode: GetterReturn,
    docs: &[String],
    cfg: &[Attribute],
    deprecated: &[Attribute],
    const_kw: &TokenStream,
) -> TokenStream {
    let (ret_ty, expr, is_const_safe) = direct_view(ty, mode, quote! { &self.#field_ident });
    let ckw = if is_const_safe { const_kw.clone() } else { TokenStream::new() };
    quote! {
        #(#[doc = #docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis #ckw fn #method(&self) -> #ret_ty {
            #expr
        }
    }
}

fn emit_slot_getter(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
    cfg: &BuilderGetterConfig,
    st: &Ident,
    default_prefix: &str,
) -> Result<TokenStream> {
    let vis = cfg.vis.as_ref().unwrap_or(&field.vis);
    let method = resolve_getter_ident(cfg, default_prefix, &field.stem, field.ident.span())?;
    let docs = field_docs(&field.stem, &field.doc_lines, "Returns", "");
    let storage = &field.storage_ident;
    let slot = &field.slot_ident;
    let state_mod = &spec.state_mod;
    let crate_path = &spec.crate_path;
    let fcfg = &field.cfg_attrs;
    let deprecated = &field.deprecated_attrs;
    let ty = &field.ty;

    if field.is_required() {
        let borrow_expr = if spec.const_mode.is_const() {
            quote! { #crate_path::state::const_unwrap(::core::option::Option::as_ref(&self.#storage)) }
        } else {
            quote! {
                <#st::#slot as #crate_path::state::AssignedSlot<#state_mod::members::#slot>>::as_value(
                    &self.#storage
                )
            }
        };
        let (ret_ty, expr, is_const_safe) = direct_view(ty, cfg.mode, borrow_expr);
        let ckw = if spec.const_mode.is_const() && is_const_safe {
            quote! { const }
        } else {
            TokenStream::new()
        };
        Ok(quote! {
            #(#[doc = #docs])*
            #(#fcfg)*
            #(#deprecated)*
            #[must_use]
            #vis #ckw fn #method(&self) -> #ret_ty
            where
                #st::#slot: #crate_path::state::AssignedSlot<#state_mod::members::#slot>,
            {
                #expr
            }
        })
    } else {
        let opt_ref = if spec.const_mode.is_const() {
            quote! { ::core::option::Option::as_ref(&self.#storage) }
        } else {
            quote! { <#st::#slot as #crate_path::state::FieldSlot>::as_option(&self.#storage) }
        };
        let (ret_ty, expr) = optional_slot_view(ty, cfg.mode, opt_ref);
        Ok(quote! {
            #(#[doc = #docs])*
            #(#fcfg)*
            #(#deprecated)*
            #[must_use]
            #vis fn #method(&self) -> #ret_ty {
                #expr
            }
        })
    }
}

fn direct_view(
    ty: &Type,
    mode: GetterReturn,
    ref_expr: TokenStream,
) -> (TokenStream, TokenStream, bool) {
    match mode {
        GetterReturn::Copy => (quote! { #ty }, quote! { *(#ref_expr) }, true),
        GetterReturn::Ref => (quote! { &#ty }, ref_expr, true),
        GetterReturn::Deref => match classify(ty) {
            FieldShape::Option(inner) => (
                quote! { ::core::option::Option<&<#inner as ::core::ops::Deref>::Target> },
                quote! { ::core::option::Option::as_deref(#ref_expr) },
                false,
            ),
            FieldShape::Bool
            | FieldShape::CopyPrim
            | FieldShape::OwnedString
            | FieldShape::OwnedPath
            | FieldShape::Reference
            | FieldShape::Vec(_)
            | FieldShape::Other => (
                quote! { &<#ty as ::core::ops::Deref>::Target },
                quote! { ::core::ops::Deref::deref(#ref_expr) },
                false,
            ),
        },
        GetterReturn::Smart => match classify(ty) {
            FieldShape::Bool | FieldShape::CopyPrim | FieldShape::Reference => {
                (quote! { #ty }, quote! { *(#ref_expr) }, true)
            }
            FieldShape::OwnedString => (
                quote! { &str },
                quote! { ::core::ops::Deref::deref(#ref_expr) },
                false,
            ),
            FieldShape::OwnedPath => (
                quote! { &::std::path::Path },
                quote! { ::core::ops::Deref::deref(#ref_expr) },
                false,
            ),
            FieldShape::Vec(elem) => (
                quote! { &[#elem] },
                quote! { ::core::ops::Deref::deref(#ref_expr) },
                false,
            ),
            FieldShape::Option(inner) => match classify(inner) {
                FieldShape::Bool | FieldShape::CopyPrim | FieldShape::Reference => {
                    (quote! { #ty }, quote! { *(#ref_expr) }, true)
                }
                FieldShape::OwnedString => (
                    quote! { ::core::option::Option<&str> },
                    quote! { ::core::option::Option::as_deref(#ref_expr) },
                    false,
                ),
                FieldShape::OwnedPath => (
                    quote! { ::core::option::Option<&::std::path::Path> },
                    quote! { ::core::option::Option::as_deref(#ref_expr) },
                    false,
                ),
                FieldShape::Vec(elem) => (
                    quote! { ::core::option::Option<&[#elem]> },
                    quote! { ::core::option::Option::as_deref(#ref_expr) },
                    false,
                ),
                FieldShape::Option(_) | FieldShape::Other => (
                    quote! { ::core::option::Option<&#inner> },
                    quote! { ::core::option::Option::as_ref(#ref_expr) },
                    false,
                ),
            },
            FieldShape::Other => (quote! { &#ty }, ref_expr, true),
        },
    }
}

fn optional_slot_view(
    ty: &Type,
    mode: GetterReturn,
    opt_ref: TokenStream,
) -> (TokenStream, TokenStream) {
    let copied_expr = quote! {
        match #opt_ref {
            ::core::option::Option::Some(__bok_v) => ::core::option::Option::Some(*__bok_v),
            ::core::option::Option::None => ::core::option::Option::None,
        }
    };
    match mode {
        GetterReturn::Copy => (quote! { ::core::option::Option<#ty> }, copied_expr),
        GetterReturn::Ref => (quote! { ::core::option::Option<&#ty> }, opt_ref),
        GetterReturn::Deref => (
            quote! { ::core::option::Option<&<#ty as ::core::ops::Deref>::Target> },
            quote! { ::core::option::Option::map(#opt_ref, ::core::ops::Deref::deref) },
        ),
        GetterReturn::Smart => match classify(ty) {
            FieldShape::Bool | FieldShape::CopyPrim | FieldShape::Reference => {
                (quote! { ::core::option::Option<#ty> }, copied_expr)
            }
            FieldShape::OwnedString => (
                quote! { ::core::option::Option<&str> },
                quote! { ::core::option::Option::map(#opt_ref, ::core::ops::Deref::deref) },
            ),
            FieldShape::OwnedPath => (
                quote! { ::core::option::Option<&::std::path::Path> },
                quote! { ::core::option::Option::map(#opt_ref, ::core::ops::Deref::deref) },
            ),
            FieldShape::Vec(elem) => (
                quote! { ::core::option::Option<&[#elem]> },
                quote! { ::core::option::Option::map(#opt_ref, ::core::ops::Deref::deref) },
            ),
            FieldShape::Option(inner) => match classify(inner) {
                FieldShape::Bool | FieldShape::CopyPrim | FieldShape::Reference => (
                    quote! { ::core::option::Option<#inner> },
                    quote! { ::core::option::Option::flatten(#copied_expr) },
                ),
                FieldShape::OwnedString => (
                    quote! { ::core::option::Option<&str> },
                    quote! { ::core::option::Option::and_then(#opt_ref, ::core::option::Option::as_deref) },
                ),
                FieldShape::OwnedPath => (
                    quote! { ::core::option::Option<&::std::path::Path> },
                    quote! { ::core::option::Option::and_then(#opt_ref, ::core::option::Option::as_deref) },
                ),
                FieldShape::Vec(elem) => (
                    quote! { ::core::option::Option<&[#elem]> },
                    quote! { ::core::option::Option::and_then(#opt_ref, ::core::option::Option::as_deref) },
                ),
                FieldShape::Option(_) | FieldShape::Other => (
                    quote! { ::core::option::Option<&#inner> },
                    quote! { ::core::option::Option::and_then(#opt_ref, ::core::option::Option::as_ref) },
                ),
            },
            FieldShape::Other => (quote! { ::core::option::Option<&#ty> }, opt_ref),
        },
    }
}
