//! Orchestrate typestate builder struct, trait impls, and inherent `impl`
//! emission.

mod derives;
mod entry;
mod finish;
mod generics;
mod getters;

use proc_macro2::TokenStream;
use quote::quote;
use syn::Result;

use self::derives::{emit_builder_derives, emit_default_impl, emit_into_future};
use self::entry::{emit_entrypoints, emit_impl_start_method};
use self::finish::emit_finish_method;
use self::generics::PhantomScope;
pub(super) use self::generics::SplitGenerics;
use self::getters::emit_builder_getters;
use super::setters::emit_field_setters;
use super::spec::{BuilderSpec, BuilderTarget};
use super::state_mod::emit_state_mod;
use crate::attr::ConstMode;

pub(crate) fn const_kw(mode: ConstMode) -> TokenStream {
    if mode.is_const() {
        quote! { const }
    } else {
        TokenStream::new()
    }
}

pub(crate) fn move_direct_fields(spec: &BuilderSpec) -> Vec<TokenStream> {
    spec.direct_fields
        .iter()
        .map(|field| {
            let ident = &field.ident;
            let cfg = &field.cfg_attrs;
            quote! { #(#cfg)* #ident: self.#ident }
        })
        .collect()
}

/// Emits the full builder for a struct or free function.
pub(crate) fn emit_builder(spec: &BuilderSpec) -> Result<TokenStream> {
    let dep_track = &spec.dep_track;
    let body = emit_builder_body(spec)?;
    let entrypoints = emit_entrypoints(spec);
    let default_impl = emit_default_impl(spec);
    Ok(quote! {
        #dep_track
        #body
        #entrypoints
        #default_impl
    })
}

/// Emits sibling items and the in-`impl` start method for an inherent or trait
/// method.
pub(crate) fn emit_method_builder(spec: &BuilderSpec) -> Result<(TokenStream, TokenStream)> {
    let external = emit_builder_body(spec)?;
    let start_method = emit_impl_start_method(spec);
    Ok((external, start_method))
}

fn emit_builder_body(spec: &BuilderSpec) -> Result<TokenStream> {
    let split = SplitGenerics::for_spec(spec);
    let state_module = emit_state_mod(spec);
    let builder_struct = emit_builder_struct(spec, &split);
    let trait_derives = emit_builder_derives(spec, &split);
    let inherent_impl = emit_inherent_impl(spec, &split)?;
    let into_future = emit_into_future(spec, &split);

    Ok(quote! {
        #state_module
        #builder_struct
        #trait_derives
        #inherent_impl
        #into_future
    })
}

fn emit_inherent_impl(spec: &BuilderSpec, split: &SplitGenerics) -> Result<TokenStream> {
    let state_mod = &spec.state_mod;
    let state_bound = quote! { #state_mod::State };
    let impl_header = split.impl_header(&state_bound);
    let st = split.state_ident();
    let cur_state = quote! { #st };
    let builder_args = split.builder_args(&cur_state);
    let where_clause = &split.where_clause;
    let builder_name = &spec.builder_name;
    let cfg_attrs = &spec.cfg_attrs;
    // Only unconditional `#[deprecated]` is collected and this impl always
    // names `#builder_name`.
    let expect_dep = (!spec.deprecated_attrs.is_empty())
        .then(|| quote! { #[expect(deprecated, reason = "generated impl for deprecated target")] });

    let mut setter_methods = Vec::with_capacity(spec.fields.len());
    for field in &spec.fields {
        if !field.is_skipped() {
            setter_methods.push(emit_field_setters(spec, field, split)?);
        }
    }
    let getter_methods = emit_builder_getters(spec, split)?;
    let finish_method = emit_finish_method(spec, split);

    Ok(quote! {
        #(#cfg_attrs)*
        #expect_dep
        impl #impl_header #builder_name #builder_args #where_clause {
            #(#setter_methods)*
            #getter_methods
            #finish_method
        }
    })
}

fn emit_builder_struct(spec: &BuilderSpec, split: &SplitGenerics) -> TokenStream {
    let header = split.struct_header(&spec.state_mod);
    let where_clause = &split.where_clause;
    let builder_name = &spec.builder_name;
    let vis = &spec.vis;
    let cfg_attrs = &spec.cfg_attrs;
    let deprecated = &spec.deprecated_attrs;
    let crate_path = &spec.crate_path;
    let st = split.state_ident();
    let doc = format!(" Typestate builder for {}.", spec.target_label());
    let scope = match &spec.target {
        BuilderTarget::Struct(_) => PhantomScope::StateOnly,
        BuilderTarget::FreeFn(_) | BuilderTarget::ImplMethod(_) => PhantomScope::IncludeGenerics,
    };
    let phantom_ty = split.phantom_state_ty(scope);

    let receiver_field = spec.receiver().map(|recv| {
        let recv_ty = recv.storage_tokens();
        quote! { __bok_receiver: #recv_ty, }
    });

    let start_fn_fields = spec.start_fn_fields.iter().map(|field| {
        let storage = &field.storage_ident;
        let ty = &field.ty;
        let cfg = &field.cfg_attrs;
        quote! { #(#cfg)* #storage: #ty }
    });

    let direct_fields = spec.direct_fields.iter().map(|field| {
        let ident = &field.ident;
        let ty = &field.ty;
        let cfg = &field.cfg_attrs;
        quote! { #(#cfg)* #ident: #ty }
    });

    let fields = spec.fields.iter().map(|field| {
        let storage = &field.storage_ident;
        let slot = &field.slot_ident;
        let ty = &field.ty;
        let cfg = &field.cfg_attrs;
        if spec.const_mode.is_const() {
            quote! { #(#cfg)* #storage: ::core::option::Option<#ty> }
        } else {
            quote! {
                #(#cfg)*
                #storage: <#st::#slot as #crate_path::state::FieldSlot>::Storage<#ty>
            }
        }
    });

    quote! {
        #(#cfg_attrs)*
        #(#deprecated)*
        #[doc = #doc]
        #[must_use]
        #vis struct #builder_name #header #where_clause {
            #receiver_field
            #(#start_fn_fields,)*
            #(#direct_fields,)*
            #(#fields,)*
            __bok_state: ::core::marker::PhantomData<#phantom_ty>,
        }
    }
}
