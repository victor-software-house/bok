//! Start methods for typestate builders.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Attribute, Ident, Lifetime};

use super::{const_kw, generics::SplitGenerics, move_direct_fields};
use crate::{
    attr::DefaultFallback,
    builder::spec::{
        BuilderSpec, BuilderTarget, DirectFieldSpec, ImplMethodTarget, StartFnFieldSpec,
        StructTarget,
    },
    setter::Conversion,
};

fn start_fn_docs_and_expect(
    spec: &BuilderSpec,
    fn_docs: &[Attribute],
) -> (Option<TokenStream>, TokenStream) {
    let builder_name = &spec.builder_name;
    let expect_dep = (!spec.deprecated_attrs.is_empty()).then(|| {
        quote! { #[expect(deprecated, reason = "generated entrypoint for deprecated item")] }
    });
    let docs = if fn_docs.is_empty() {
        let fallback = format!(" Starts a new [`{builder_name}`].");
        quote! { #[doc = #fallback] }
    } else {
        quote! { #(#fn_docs)* }
    };
    (expect_dep, docs)
}

fn elidable_receiver_lifetime<'a>(
    spec: &BuilderSpec,
    method: &'a ImplMethodTarget,
) -> Option<&'a Lifetime> {
    let lt = method.receiver.as_ref()?.elidable_lifetime()?;
    let only_method_lt = method.method_generics.lifetimes().count() == 1;
    let clean_signature =
        spec.start_fn_fields.is_empty() && method.method_generics.where_clause.is_none();
    (only_method_lt && clean_signature).then_some(lt)
}

fn start_fn_params_and_inits(fields: &[StartFnFieldSpec]) -> (Vec<TokenStream>, Vec<TokenStream>) {
    let mut params = Vec::with_capacity(fields.len());
    let mut inits = Vec::with_capacity(fields.len());
    for field in fields {
        let ident = &field.ident;
        let storage = &field.storage_ident;
        let ty = &field.ty;
        let cfg = &field.cfg_attrs;
        match field.conversion {
            Conversion::Into => {
                params.push(quote! { #(#cfg)* #ident: impl ::core::convert::Into<#ty> });
                inits.push(quote! { #(#cfg)* #storage: ::core::convert::Into::into(#ident) });
            }
            Conversion::Exact => {
                params.push(quote! { #(#cfg)* #ident: #ty });
                inits.push(quote! { #(#cfg)* #storage: #ident });
            }
        }
    }
    (params, inits)
}

fn empty_slot_inits(spec: &BuilderSpec) -> Vec<TokenStream> {
    spec.fields
        .iter()
        .map(|field| {
            let storage = &field.storage_ident;
            let cfg = &field.cfg_attrs;
            if spec.opts.const_mode.is_const() {
                quote! { #(#cfg)* #storage: ::core::option::Option::None }
            } else {
                quote! { #(#cfg)* #storage: () }
            }
        })
        .collect()
}

pub(super) fn emit_entrypoints(spec: &BuilderSpec) -> TokenStream {
    let split = SplitGenerics::for_spec(spec);
    let state_mod = &spec.state_mod;
    let empty_state = quote! { #state_mod::Empty };
    let empty_args = split.builder_args(&empty_state);
    let (start_params, start_inits) = start_fn_params_and_inits(&spec.start_fn_fields);
    let empty_inits = empty_slot_inits(spec);

    match &spec.target {
        BuilderTarget::Struct(target) => emit_struct_entrypoints(
            spec,
            target,
            &split,
            &empty_args,
            &start_params,
            &start_inits,
            &empty_inits,
        ),
        BuilderTarget::FreeFn(target) => {
            let builder_name = &spec.builder_name;
            let vis = &spec.vis;
            let cfg_attrs = &spec.cfg_attrs;
            let start_fn = &spec.start_fn;
            let ckw = const_kw(spec.opts.const_mode);
            let fn_header = split.fn_header();
            let where_clause = &split.where_clause;
            let start_attrs = &target.attrs.start_attrs;
            let (expect_dep, docs) = start_fn_docs_and_expect(spec, &target.attrs.docs);
            quote! {
                #(#cfg_attrs)*
                #(#start_attrs)*
                #expect_dep
                #docs
                #[must_use]
                #vis #ckw fn #start_fn #fn_header(#(#start_params),*) -> #builder_name #empty_args #where_clause {
                    #builder_name {
                        #(#start_inits,)*
                        #(#empty_inits,)*
                        __bok_state: ::core::marker::PhantomData,
                    }
                }
            }
        }
        BuilderTarget::ImplMethod(_) => TokenStream::new(),
    }
}

fn emit_struct_entrypoints(
    spec: &BuilderSpec,
    target: &StructTarget,
    split: &SplitGenerics,
    empty_args: &TokenStream,
    start_params: &[TokenStream],
    start_inits: &[TokenStream],
    empty_inits: &[TokenStream],
) -> TokenStream {
    let builder_name = &spec.builder_name;
    let vis = &spec.vis;
    let deprecated = &spec.deprecated_attrs;
    let start_fn = &spec.start_fn;
    let ckw = const_kw(spec.opts.const_mode);
    let direct_inits: Vec<TokenStream> = spec
        .direct_fields
        .iter()
        .map(emit_direct_field_init)
        .collect();
    let target_name = &target.target_name;
    let (impl_generics, ty_generics, where_clause) = spec.generics.split_for_impl();
    let start_doc = format!(" Starts a new [`{builder_name}`] for [`{target_name}`].");
    let to_builder_method = target
        .to_builder_fn
        .as_ref()
        .map(|to_builder_fn| emit_to_builder_method(spec, split, to_builder_fn, &ckw));
    let expect_dep = (!deprecated.is_empty())
        .then(|| quote! { #[expect(deprecated, reason = "generated impl for deprecated target")] });

    quote! {
        #expect_dep
        impl #impl_generics #target_name #ty_generics #where_clause {
            #[doc = #start_doc]
            #(#deprecated)*
            #[must_use]
            #vis #ckw fn #start_fn(#(#start_params),*) -> #builder_name #empty_args {
                #builder_name {
                    #(#start_inits,)*
                    #(#direct_inits,)*
                    #(#empty_inits,)*
                    __bok_state: ::core::marker::PhantomData,
                }
            }

            #to_builder_method
        }
    }
}

fn emit_to_builder_method(
    spec: &BuilderSpec,
    split: &SplitGenerics,
    to_builder_fn: &Ident,
    ckw: &TokenStream,
) -> TokenStream {
    let builder_name = &spec.builder_name;
    let state_mod = &spec.state_mod;
    let vis = &spec.vis;
    let deprecated = &spec.deprecated_attrs;
    let all_set_state = quote! { #state_mod::AllSet };
    let all_set_args = split.builder_args(&all_set_state);
    let start_move_inits = spec.start_fn_fields.iter().map(|field| {
        let ident = &field.ident;
        let storage = &field.storage_ident;
        let cfg = &field.cfg_attrs;
        quote! { #(#cfg)* #storage: self.#ident }
    });
    let direct_move_inits = move_direct_fields(spec);
    let move_inits = spec.fields.iter().map(|field| {
        let ident = &field.ident;
        let storage = &field.storage_ident;
        let cfg = &field.cfg_attrs;
        if spec.opts.const_mode.is_const() {
            quote! { #(#cfg)* #storage: ::core::option::Option::Some(self.#ident) }
        } else {
            quote! { #(#cfg)* #storage: self.#ident }
        }
    });
    let doc = format!(" Converts `self` into a pre-populated [`{builder_name}`].");
    quote! {
        #[doc = #doc]
        #(#deprecated)*
        #[must_use]
        #vis #ckw fn #to_builder_fn(self) -> #builder_name #all_set_args {
            #builder_name {
                #(#start_move_inits,)*
                #(#direct_move_inits,)*
                #(#move_inits,)*
                __bok_state: ::core::marker::PhantomData,
            }
        }
    }
}

pub(super) fn emit_impl_start_method(spec: &BuilderSpec) -> TokenStream {
    let BuilderTarget::ImplMethod(method) = &spec.target else {
        return TokenStream::new();
    };
    let builder_split = SplitGenerics::for_spec(spec);
    let method_split = SplitGenerics::from_generics(&method.method_generics);
    let elide_lt = elidable_receiver_lifetime(spec, method);
    let fn_header = method_split.fn_header_without_lifetime(elide_lt);
    let method_where = &method_split.where_clause;
    let builder_name = &spec.builder_name;
    let state_mod = &spec.state_mod;
    let vis = if method.call_trait_name.is_some() {
        quote! {}
    } else {
        let v = &spec.vis;
        quote! { #v }
    };
    let ckw = const_kw(spec.opts.const_mode);
    let cfg_attrs = &spec.cfg_attrs;
    let start_attrs = &method.attrs.start_attrs;
    let start_fn = &spec.start_fn;
    let empty_state = quote! { #state_mod::Empty };
    let empty_args = builder_split.builder_args_eliding(&empty_state, elide_lt);

    let mut params = Vec::new();
    if let Some(recv) = method.receiver.as_ref() {
        params.push(recv.start_param(elide_lt));
    }
    let (start_params, start_inits) = start_fn_params_and_inits(&spec.start_fn_fields);
    params.extend(start_params);

    let recv_init = method
        .receiver
        .as_ref()
        .map(|_| quote! { __bok_receiver: self, });
    let empty_inits = empty_slot_inits(spec);
    let (expect_dep, docs) = start_fn_docs_and_expect(spec, &method.attrs.docs);

    quote! {
        #(#cfg_attrs)*
        #(#start_attrs)*
        #expect_dep
        #docs
        #[must_use]
        #vis #ckw fn #start_fn #fn_header(#(#params),*) -> #builder_name #empty_args #method_where {
            #builder_name {
                #recv_init
                #(#start_inits,)*
                #(#empty_inits,)*
                __bok_state: ::core::marker::PhantomData,
            }
        }
    }
}

fn emit_direct_field_init(field: &DirectFieldSpec) -> TokenStream {
    let ident = &field.ident;
    let cfg = &field.cfg_attrs;
    match &field.init {
        DefaultFallback::TraitDefault => {
            quote! { #(#cfg)* #ident: ::core::default::Default::default() }
        }
        DefaultFallback::Expr(expr) => quote! { #(#cfg)* #ident: #expr },
    }
}
