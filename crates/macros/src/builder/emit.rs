//! Orchestrate typestate builder struct, `Debug`, and inherent `impl` emission.

mod entry;
mod finish;
mod generics;

use proc_macro2::TokenStream;
use quote::quote;
use syn::Result;

use self::entry::{emit_entrypoints, emit_impl_start_method};
use self::finish::emit_finish_method;
use self::generics::PhantomScope;
pub(super) use self::generics::SplitGenerics;
use super::setters::emit_field_setters;
use super::spec::{BuilderSpec, BuilderTarget};
use super::state_mod::emit_state_mod;

/// Emits the full builder for a struct or free function.
pub(crate) fn emit_builder(spec: &BuilderSpec) -> Result<TokenStream> {
    let body = emit_builder_body(spec)?;
    let entrypoints = emit_entrypoints(spec);
    Ok(quote! {
        #body
        #entrypoints
    })
}

/// Emits sibling items and the in-`impl` start method for an inherent method.
pub(crate) fn emit_method_builder(spec: &BuilderSpec) -> Result<(TokenStream, TokenStream)> {
    let external = emit_builder_body(spec)?;
    let start_method = emit_impl_start_method(spec);
    Ok((external, start_method))
}

fn emit_builder_body(spec: &BuilderSpec) -> Result<TokenStream> {
    let split = SplitGenerics::for_spec(spec);
    let state_module = emit_state_mod(spec);
    let builder_struct = emit_builder_struct(spec, &split);
    let debug_impl = emit_debug_impl(spec, &split);
    let inherent_impl = emit_inherent_impl(spec, &split)?;

    Ok(quote! {
        #state_module
        #builder_struct
        #debug_impl
        #inherent_impl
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
    let deprecated = &spec.deprecated_attrs;

    let mut setter_methods = Vec::with_capacity(spec.fields.len());
    for field in &spec.fields {
        if !field.is_skipped() {
            setter_methods.push(emit_field_setters(spec, field, split)?);
        }
    }
    let finish_method = emit_finish_method(spec, split);

    Ok(quote! {
        #(#cfg_attrs)*
        #(#deprecated)*
        impl #impl_header #builder_name #builder_args #where_clause {
            #(#setter_methods)*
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

    let direct_fields = spec.direct_fields.iter().map(|field| {
        let ident = &field.ident;
        let ty = &field.ty;
        quote! { #ident: #ty }
    });

    let fields = spec.fields.iter().map(|field| {
        let storage = &field.storage_ident;
        let slot = &field.slot_ident;
        let ty = &field.ty;
        quote! {
            #storage: <#st::#slot as #crate_path::state::FieldSlot>::Storage<#ty>
        }
    });

    quote! {
        #(#cfg_attrs)*
        #(#deprecated)*
        #[doc = #doc]
        #[must_use]
        #vis struct #builder_name #header #where_clause {
            #receiver_field
            #(#direct_fields,)*
            #(#fields,)*
            __bok_state: ::core::marker::PhantomData<#phantom_ty>,
        }
    }
}

fn emit_debug_impl(spec: &BuilderSpec, split: &SplitGenerics) -> TokenStream {
    let state_mod = &spec.state_mod;
    let state_bound = quote! { #state_mod::State };
    let impl_header = split.impl_header(&state_bound);
    let st = split.state_ident();
    let state_ty = quote! { #st };
    let builder_args = split.builder_args(&state_ty);
    let where_clause = &split.where_clause;
    let builder_name = &spec.builder_name;
    let crate_path = &spec.crate_path;
    let cfg_attrs = &spec.cfg_attrs;
    let deprecated = &spec.deprecated_attrs;

    let receiver_debug = spec
        .receiver()
        .map(|_| quote! { .field("self", &"<receiver>") });

    let direct_debug_fields = spec.direct_fields.iter().map(|field| {
        let ident = &field.ident;
        quote! {
            .field_with(::core::stringify!(#ident), |f| f.write_str("<field>"))
        }
    });

    let debug_fields = spec.fields.iter().map(|field| {
        let ident = &field.ident;
        let storage = &field.storage_ident;
        let slot = &field.slot_ident;
        let ty = &field.ty;
        quote! {
            .field_with(::core::stringify!(#ident), |f| {
                <#st::#slot as #crate_path::state::FieldSlot>::fmt_slot::<#ty>(&self.#storage, f)
            })
        }
    });

    quote! {
        #(#cfg_attrs)*
        #(#deprecated)*
        impl #impl_header ::core::fmt::Debug for #builder_name #builder_args #where_clause {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                f.debug_struct(::core::stringify!(#builder_name))
                    #receiver_debug
                    #(#direct_debug_fields)*
                    #(#debug_fields)*
                    .finish()
            }
        }
    }
}
