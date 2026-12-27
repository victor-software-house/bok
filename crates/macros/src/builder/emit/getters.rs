//! Builder `#[bok(getter)]` readers emitted inside the builder's `impl` block.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{Attribute, Ident, Result, Type, Visibility};

use super::super::spec::{BuilderFieldSpec, BuilderSpec};
use super::generics::SplitGenerics;
use crate::attr::{BuilderGetterConfig, GetterReturn, field_docs, prefixed_ident, raw_stem};
use crate::classify::view::{
    ValueAccess, render_direct_view, render_optional_view, resolve_getter_view,
};

/// Emits all requested builder getters for `start_fn`, `field`, and typestate
/// fields.
pub(super) fn emit_builder_getters(
    spec: &BuilderSpec,
    split: &SplitGenerics,
) -> Result<TokenStream> {
    let mut out = TokenStream::new();
    let const_kw = if spec.const_mode.is_const() {
        quote! { const }
    } else {
        TokenStream::new()
    };

    for field in &spec.start_fn_fields {
        let Some(cfg) = &field.getter else {
            continue;
        };
        let vis = cfg.vis.as_ref().unwrap_or(&field.vis);
        let method = resolve_getter_ident(spec, cfg, &field.stem, field.ident.span())?;
        let docs = field_docs(&field.stem, &field.doc_lines, "Returns", "");
        out.extend(emit_direct_getter(
            spec,
            vis,
            &method,
            &field.storage_ident,
            &field.ty,
            cfg.mode,
            &docs,
            &field.cfg_attrs,
            &field.deprecated_attrs,
            &const_kw,
        ));
    }

    for field in &spec.direct_fields {
        let Some(cfg) = &field.getter else {
            continue;
        };
        let stem = raw_stem(&field.ident);
        let vis = cfg.vis.as_ref().unwrap_or(&field.vis);
        let method = resolve_getter_ident(spec, cfg, &stem, field.ident.span())?;
        let docs = field_docs(&stem, &field.doc_lines, "Returns", "");
        out.extend(emit_direct_getter(
            spec,
            vis,
            &method,
            &field.ident,
            &field.ty,
            cfg.mode,
            &docs,
            &field.cfg_attrs,
            &field.deprecated_attrs,
            &const_kw,
        ));
    }

    let state = split.state_ident();
    for field in &spec.fields {
        let Some(cfg) = &field.getter else {
            continue;
        };
        out.extend(emit_slot_getter(spec, field, cfg, state)?);
    }

    Ok(out)
}

fn resolve_getter_ident(
    spec: &BuilderSpec,
    cfg: &BuilderGetterConfig,
    stem: &str,
    span: Span,
) -> Result<Ident> {
    cfg.name.as_ref().map_or_else(
        || prefixed_ident(spec.effective_getter_prefix(cfg), stem, span),
        |exact| prefixed_ident("", exact, span),
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal helper emitting a direct getter on a non-slot builder field"
)]
fn emit_direct_getter(
    spec: &BuilderSpec,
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
    let view = resolve_getter_view(ty, mode, &spec.extra_copy);
    let (ret_ty, expr, is_const_safe) =
        render_direct_view(&view, ValueAccess::SelfField(field_ident));
    let kw = if is_const_safe { const_kw.clone() } else { TokenStream::new() };
    quote! {
        #(#[doc = #docs])*
        #(#cfg)*
        #(#deprecated)*
        #[must_use]
        #vis #kw fn #method(&self) -> #ret_ty {
            #expr
        }
    }
}

fn emit_slot_getter(
    spec: &BuilderSpec,
    field: &BuilderFieldSpec,
    cfg: &BuilderGetterConfig,
    state: &Ident,
) -> Result<TokenStream> {
    let vis = cfg.vis.as_ref().unwrap_or(&field.vis);
    let method = resolve_getter_ident(spec, cfg, &field.stem, field.ident.span())?;
    let docs = field_docs(&field.stem, &field.doc_lines, "Returns", "");
    let storage = &field.storage_ident;
    let slot = &field.slot_ident;
    let state_mod = &spec.state_mod;
    let crate_path = &spec.crate_path;
    let field_cfg = &field.cfg_attrs;
    let deprecated = &field.deprecated_attrs;
    let ty = &field.ty;

    if field.is_required() {
        let borrow_expr = if spec.const_mode.is_const() {
            quote! { #crate_path::state::const_unwrap(::core::option::Option::as_ref(&self.#storage)) }
        } else {
            quote! {
                <#state::#slot as #crate_path::state::AssignedSlot<#state_mod::members::#slot>>::as_value(
                    &self.#storage
                )
            }
        };
        let view = resolve_getter_view(ty, cfg.mode, &spec.extra_copy);
        let (ret_ty, expr, is_const_safe) =
            render_direct_view(&view, ValueAccess::Borrowed(borrow_expr));
        let const_kw = if spec.const_mode.is_const() && is_const_safe {
            quote! { const }
        } else {
            TokenStream::new()
        };
        Ok(quote! {
            #(#[doc = #docs])*
            #(#field_cfg)*
            #(#deprecated)*
            #[must_use]
            #vis #const_kw fn #method(&self) -> #ret_ty
            where
                #state::#slot: #crate_path::state::AssignedSlot<#state_mod::members::#slot>,
            {
                #expr
            }
        })
    } else {
        let opt_ref = if spec.const_mode.is_const() {
            quote! { ::core::option::Option::as_ref(&self.#storage) }
        } else {
            quote! { <#state::#slot as #crate_path::state::FieldSlot>::as_option(&self.#storage) }
        };
        let (ret_ty, expr) = render_optional_view(ty, cfg.mode, &spec.extra_copy, opt_ref);
        Ok(quote! {
            #(#[doc = #docs])*
            #(#field_cfg)*
            #(#deprecated)*
            #[must_use]
            #vis fn #method(&self) -> #ret_ty {
                #expr
            }
        })
    }
}
