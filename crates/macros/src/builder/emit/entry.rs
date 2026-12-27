//! Start methods for typestate builders.

use proc_macro2::TokenStream;
use quote::quote;

use super::super::spec::{BuilderSpec, BuilderTarget, DirectFieldSpec, ReceiverSpec};
use super::generics::SplitGenerics;
use crate::attr::DefaultFallback;

pub(super) fn emit_entrypoints(spec: &BuilderSpec) -> TokenStream {
    let split = SplitGenerics::for_spec(spec);
    let builder_name = &spec.builder_name;
    let state_mod = &spec.state_mod;
    let vis = &spec.vis;
    let cfg_attrs = &spec.cfg_attrs;
    let deprecated = &spec.deprecated_attrs;
    let start_fn = &spec.start_fn;
    let empty_state = quote! { #state_mod::Empty };
    let empty_args = split.builder_args(&empty_state);
    let direct_inits: Vec<TokenStream> = spec
        .direct_fields
        .iter()
        .map(emit_direct_field_init)
        .collect();
    let empty_inits: Vec<TokenStream> = spec
        .fields
        .iter()
        .map(|field| {
            let storage = &field.storage_ident;
            quote! { #storage: () }
        })
        .collect();

    match &spec.target {
        BuilderTarget::Struct(target) => {
            let target_name = &target.target_name;
            let (impl_generics, ty_generics, where_clause) = spec.generics.split_for_impl();
            let start_doc = format!(" Starts a new [`{builder_name}`] for [`{target_name}`].");
            let to_builder_method = target.to_builder_fn.as_ref().map(|to_builder_fn| {
                let all_set_state = quote! { #state_mod::AllSet };
                let all_set_args = split.builder_args(&all_set_state);
                let direct_move_inits = spec.direct_fields.iter().map(|field| {
                    let ident = &field.ident;
                    quote! { #ident: self.#ident }
                });
                let move_inits = spec.fields.iter().map(|field| {
                    let ident = &field.ident;
                    let storage = &field.storage_ident;
                    quote! { #storage: self.#ident }
                });
                let doc = format!(" Converts `self` into a pre-populated [`{builder_name}`].");
                quote! {
                    #[doc = #doc]
                    #[must_use]
                    #vis fn #to_builder_fn(self) -> #builder_name #all_set_args {
                        #builder_name {
                            #(#direct_move_inits,)*
                            #(#move_inits,)*
                            __bok_state: ::core::marker::PhantomData,
                        }
                    }
                }
            });

            quote! {
                #(#deprecated)*
                impl #impl_generics #target_name #ty_generics #where_clause {
                    #[doc = #start_doc]
                    #[must_use]
                    #vis fn #start_fn() -> #builder_name #empty_args {
                        #builder_name {
                            #(#direct_inits,)*
                            #(#empty_inits,)*
                            __bok_state: ::core::marker::PhantomData,
                        }
                    }

                    #to_builder_method
                }
            }
        }
        BuilderTarget::FreeFn(target) => {
            let fn_header = split.fn_header();
            let where_clause = &split.where_clause;
            let fn_docs = &target.fn_docs;
            let start_attrs = &target.start_attrs;
            let docs = if fn_docs.is_empty() {
                let fallback = format!(" Starts a new [`{builder_name}`].");
                quote! { #[doc = #fallback] }
            } else {
                quote! { #(#fn_docs)* }
            };
            quote! {
                #(#cfg_attrs)*
                #(#start_attrs)*
                #docs
                #[must_use]
                #vis fn #start_fn #fn_header() -> #builder_name #empty_args #where_clause {
                    #builder_name {
                        #(#empty_inits,)*
                        __bok_state: ::core::marker::PhantomData,
                    }
                }
            }
        }
        BuilderTarget::ImplMethod(_) => TokenStream::new(),
    }
}

pub(super) fn emit_impl_start_method(spec: &BuilderSpec) -> TokenStream {
    let BuilderTarget::ImplMethod(method) = &spec.target else {
        return TokenStream::new();
    };
    let builder_split = SplitGenerics::for_spec(spec);
    let method_split = SplitGenerics::from_generics(&method.method_generics);
    let fn_header = method_split.fn_header();
    let method_where = &method_split.where_clause;
    let builder_name = &spec.builder_name;
    let state_mod = &spec.state_mod;
    let vis = &spec.vis;
    let cfg_attrs = &spec.cfg_attrs;
    let start_attrs = &method.start_attrs;
    let start_fn = &spec.start_fn;
    let empty_state = quote! { #state_mod::Empty };
    let empty_args = builder_split.builder_args(&empty_state);

    let recv_param = method.receiver.as_ref().map(ReceiverSpec::start_param);
    let recv_init = method
        .receiver
        .as_ref()
        .map(|_| quote! { __bok_receiver: self, });
    let empty_inits = spec.fields.iter().map(|field| {
        let storage = &field.storage_ident;
        quote! { #storage: () }
    });
    let fn_docs = &method.fn_docs;
    let docs = if fn_docs.is_empty() {
        let fallback = format!(" Starts a new [`{builder_name}`].");
        quote! { #[doc = #fallback] }
    } else {
        quote! { #(#fn_docs)* }
    };

    quote! {
        #(#cfg_attrs)*
        #(#start_attrs)*
        #docs
        #[must_use]
        #vis fn #start_fn #fn_header(#recv_param) -> #builder_name #empty_args #method_where {
            #builder_name {
                #recv_init
                #(#empty_inits,)*
                __bok_state: ::core::marker::PhantomData,
            }
        }
    }
}

fn emit_direct_field_init(field: &DirectFieldSpec) -> TokenStream {
    let ident = &field.ident;
    match &field.init {
        DefaultFallback::TraitDefault => quote! { #ident: ::core::default::Default::default() },
        DefaultFallback::Expr(expr) => quote! { #ident: #expr },
    }
}
