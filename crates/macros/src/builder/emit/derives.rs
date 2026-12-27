//! Trait impls (`Debug`, `Clone`, `PartialEq`, `Eq`, `IntoFuture`, `Default`)
//! for typestate builders.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Attribute, Ident, ReturnType, Type};

use super::super::spec::{BuilderSpec, BuilderTarget};
use super::generics::SplitGenerics;
use crate::attr::{DefaultImplMode, IntoFutureMode};

// Only unconditional `#[deprecated]` is collected and every generated impl
// names the deprecated builder or target type, keeping `#[expect(deprecated)]`
// fulfilled.
fn expect_dep_attr(spec: &BuilderSpec) -> Option<TokenStream> {
    (!spec.deprecated_attrs.is_empty())
        .then(|| quote! { #[expect(deprecated, reason = "generated impl for deprecated target")] })
}

/// Emits `Debug` plus any opted-in `Clone`, `PartialEq`, and `Eq` impls.
pub(super) fn emit_builder_derives(spec: &BuilderSpec, split: &SplitGenerics) -> TokenStream {
    let debug = emit_debug_impl(spec, split);
    let clone = spec
        .builder_derives
        .has_clone()
        .then(|| emit_clone_impl(spec, split));
    let partial_eq = spec
        .builder_derives
        .has_partial_eq()
        .then(|| emit_partial_eq_impl(spec, split));
    let eq = spec
        .builder_derives
        .has_eq()
        .then(|| emit_eq_impl(spec, split));
    quote! {
        #debug
        #clone
        #partial_eq
        #eq
    }
}

/// Emits `impl Default` on the target struct when `#[bok(default_impl)]` is
/// set.
pub(super) fn emit_default_impl(spec: &BuilderSpec) -> TokenStream {
    if spec.default_impl != DefaultImplMode::DeriveFromBuilder {
        return TokenStream::new();
    }
    let BuilderTarget::Struct(target) = &spec.target else {
        return TokenStream::new();
    };
    let target_name = &target.target_name;
    let (impl_generics, ty_generics, where_clause) = spec.generics.split_for_impl();
    let start_fn = &spec.start_fn;
    let finish_fn = &spec.finish_fn;
    let expect_dep = expect_dep_attr(spec);
    quote! {
        #expect_dep
        impl #impl_generics ::core::default::Default for #target_name #ty_generics #where_clause {
            fn default() -> Self {
                Self::#start_fn().#finish_fn()
            }
        }
    }
}

/// Emits `impl IntoFuture` on an `async` builder when `#[bok(into_future)]` is
/// set.
pub(super) fn emit_into_future(spec: &BuilderSpec, split: &SplitGenerics) -> TokenStream {
    let Some(mode) = spec.into_future else {
        return TokenStream::new();
    };
    let return_ty = match &spec.target {
        BuilderTarget::FreeFn(target) if target.asyncness.is_some() => &target.return_ty,
        BuilderTarget::ImplMethod(target) if target.asyncness.is_some() => &target.return_ty,
        BuilderTarget::Struct(_) | BuilderTarget::FreeFn(_) | BuilderTarget::ImplMethod(_) => {
            return TokenStream::new();
        }
    };
    let output_ty = match return_ty {
        ReturnType::Default => quote! { () },
        ReturnType::Type(_, ty) => quote! { #ty },
    };
    let state_mod = &spec.state_mod;
    let state_bound = quote! { #state_mod::State };
    let impl_header = split.impl_header(&state_bound);
    let st = split.state_ident();
    let cur_state = quote! { #st };
    let builder_args = split.builder_args(&cur_state);
    let builder_name = &spec.builder_name;
    let finish_fn = &spec.finish_fn;
    let crate_path = &spec.crate_path;
    let cfg_attrs = &spec.cfg_attrs;
    let expect_dep = expect_dep_attr(spec);

    let mut preds: Vec<TokenStream> = split
        .where_clause
        .iter()
        .flat_map(|wc| wc.predicates.iter().map(|p| quote! { #p }))
        .collect();
    for field in &spec.fields {
        if field.is_required() {
            let slot = &field.slot_ident;
            preds.push(quote! {
                #st::#slot: #crate_path::state::AssignedSlot<#state_mod::members::#slot>
            });
        }
    }

    let lts = split.lifetime_args();
    let fut_lt = lts.first().map_or_else(
        || quote! { 'static },
        |first| {
            for rest in lts.iter().skip(1) {
                preds.push(quote! { #rest: #first });
            }
            quote! { #first }
        },
    );
    for ty_arg in split.type_args() {
        preds.push(quote! { #ty_arg: #fut_lt });
    }
    preds.push(quote! { #st: #fut_lt });
    let send_bound = match mode {
        IntoFutureMode::Send => {
            preds.push(quote! { Self: ::core::marker::Send + #fut_lt });
            for ty_arg in split.type_args() {
                preds.push(quote! { #ty_arg: ::core::marker::Send });
            }
            quote! { + ::core::marker::Send }
        }
        IntoFutureMode::Local => {
            preds.push(quote! { Self: #fut_lt });
            TokenStream::new()
        }
    };
    let where_tokens = if preds.is_empty() {
        TokenStream::new()
    } else {
        quote! { where #(#preds,)* }
    };

    quote! {
        #(#cfg_attrs)*
        #expect_dep
        impl #impl_header ::core::future::IntoFuture for #builder_name #builder_args #where_tokens {
            type Output = #output_ty;
            type IntoFuture = ::core::pin::Pin<
                #crate_path::__private::alloc::boxed::Box<
                    dyn ::core::future::Future<Output = #output_ty> #send_bound + #fut_lt
                >
            >;

            fn into_future(self) -> Self::IntoFuture {
                #crate_path::__private::alloc::boxed::Box::pin(self.#finish_fn())
            }
        }
    }
}

fn slot_storage_ty(spec: &BuilderSpec, st: &Ident, slot: &Ident, ty: &Type) -> TokenStream {
    let crate_path = &spec.crate_path;
    if spec.const_mode.is_const() {
        quote! { ::core::option::Option<#ty> }
    } else {
        quote! { <#st::#slot as #crate_path::state::FieldSlot>::Storage<#ty> }
    }
}

fn trait_where_clause(
    spec: &BuilderSpec,
    split: &SplitGenerics,
    trait_path: &TokenStream,
) -> TokenStream {
    let st = split.state_ident();
    let mut preds: Vec<TokenStream> = split
        .where_clause
        .iter()
        .flat_map(|wc| wc.predicates.iter().map(|p| quote! { #p }))
        .collect();
    if let Some(recv) = spec.receiver() {
        let recv_ty = recv.storage_tokens();
        preds.push(quote! { #recv_ty: #trait_path });
    }
    for field in &spec.start_fn_fields {
        let ty = &field.ty;
        preds.push(quote! { #ty: #trait_path });
    }
    for field in &spec.direct_fields {
        let ty = &field.ty;
        preds.push(quote! { #ty: #trait_path });
    }
    for field in &spec.fields {
        let storage_ty = slot_storage_ty(spec, st, &field.slot_ident, &field.ty);
        preds.push(quote! { #storage_ty: #trait_path });
    }
    if preds.is_empty() {
        TokenStream::new()
    } else {
        quote! { where #(#preds,)* }
    }
}

fn any_field_has_cfg(spec: &BuilderSpec) -> bool {
    spec.start_fn_fields.iter().any(|f| !f.cfg_attrs.is_empty())
        || spec.direct_fields.iter().any(|f| !f.cfg_attrs.is_empty())
        || spec.fields.iter().any(|f| !f.cfg_attrs.is_empty())
}

fn debug_entries(spec: &BuilderSpec, st: &Ident) -> Vec<(Vec<Attribute>, TokenStream)> {
    let crate_path = &spec.crate_path;
    let value_debug = spec.builder_derives.has_debug();
    let mut entries = Vec::new();
    if spec.receiver().is_some() {
        let call = if value_debug {
            quote! { .field("self", &self.__bok_receiver) }
        } else {
            quote! { .field("self", &"<receiver>") }
        };
        entries.push((Vec::new(), call));
    }
    for field in &spec.start_fn_fields {
        let ident = &field.ident;
        let storage = &field.storage_ident;
        let call = if value_debug {
            quote! { .field(::core::stringify!(#ident), &self.#storage) }
        } else {
            quote! { .field_with(::core::stringify!(#ident), |f| f.write_str("<set>")) }
        };
        entries.push((field.cfg_attrs.clone(), call));
    }
    for field in &spec.direct_fields {
        let ident = &field.ident;
        let call = if value_debug {
            quote! { .field(::core::stringify!(#ident), &self.#ident) }
        } else {
            quote! { .field_with(::core::stringify!(#ident), |f| f.write_str("<field>")) }
        };
        entries.push((field.cfg_attrs.clone(), call));
    }
    for field in &spec.fields {
        let ident = &field.ident;
        let storage = &field.storage_ident;
        let slot = &field.slot_ident;
        let ty = &field.ty;
        let call = if spec.const_mode.is_const() {
            if value_debug {
                quote! {
                    .field_with(::core::stringify!(#ident), |f| match &self.#storage {
                        ::core::option::Option::Some(v) => ::core::fmt::Debug::fmt(v, f),
                        ::core::option::Option::None => f.write_str("<unset>"),
                    })
                }
            } else {
                quote! {
                    .field_with(::core::stringify!(#ident), |f| match &self.#storage {
                        ::core::option::Option::Some(_) => f.write_str("<set>"),
                        ::core::option::Option::None => f.write_str("<unset>"),
                    })
                }
            }
        } else if value_debug {
            quote! {
                .field_with(::core::stringify!(#ident), |f| {
                    <#st::#slot as #crate_path::state::FieldSlot>::fmt_slot_debug::<#ty>(&self.#storage, f)
                })
            }
        } else {
            quote! {
                .field_with(::core::stringify!(#ident), |f| {
                    <#st::#slot as #crate_path::state::FieldSlot>::fmt_slot::<#ty>(&self.#storage, f)
                })
            }
        };
        entries.push((field.cfg_attrs.clone(), call));
    }
    entries
}

fn emit_debug_impl(spec: &BuilderSpec, split: &SplitGenerics) -> TokenStream {
    let state_mod = &spec.state_mod;
    let state_bound = quote! { #state_mod::State };
    let impl_header = split.impl_header(&state_bound);
    let st = split.state_ident();
    let state_ty = quote! { #st };
    let builder_args = split.builder_args(&state_ty);
    let builder_name = &spec.builder_name;
    let cfg_attrs = &spec.cfg_attrs;
    let expect_dep = expect_dep_attr(spec);

    let where_clause = if spec.builder_derives.has_debug() {
        trait_where_clause(spec, split, &quote! { ::core::fmt::Debug })
    } else {
        let wc = &split.where_clause;
        quote! { #wc }
    };

    let entries = debug_entries(spec, st);
    let body = if any_field_has_cfg(spec) {
        let stmts = entries.iter().map(|(cfg, call)| {
            quote! { #(#cfg)* { __bok_dbg #call; } }
        });
        quote! {
            let mut __bok_dbg = f.debug_struct(::core::stringify!(#builder_name));
            #(#stmts)*
            __bok_dbg.finish()
        }
    } else {
        let calls = entries.iter().map(|(_, call)| call);
        quote! {
            f.debug_struct(::core::stringify!(#builder_name))
                #(#calls)*
                .finish()
        }
    };

    quote! {
        #(#cfg_attrs)*
        #expect_dep
        impl #impl_header ::core::fmt::Debug for #builder_name #builder_args #where_clause {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                #body
            }
        }
    }
}

fn emit_clone_impl(spec: &BuilderSpec, split: &SplitGenerics) -> TokenStream {
    let state_mod = &spec.state_mod;
    let state_bound = quote! { #state_mod::State };
    let impl_header = split.impl_header(&state_bound);
    let st = split.state_ident();
    let state_ty = quote! { #st };
    let builder_args = split.builder_args(&state_ty);
    let builder_name = &spec.builder_name;
    let cfg_attrs = &spec.cfg_attrs;
    let expect_dep = expect_dep_attr(spec);
    let where_clause = trait_where_clause(spec, split, &quote! { ::core::clone::Clone });

    let recv = spec
        .receiver()
        .map(|_| quote! { __bok_receiver: ::core::clone::Clone::clone(&self.__bok_receiver), });
    let start_inits = spec.start_fn_fields.iter().map(|field| {
        let storage = &field.storage_ident;
        let cfg = &field.cfg_attrs;
        quote! { #(#cfg)* #storage: ::core::clone::Clone::clone(&self.#storage) }
    });
    let direct_inits = spec.direct_fields.iter().map(|field| {
        let ident = &field.ident;
        let cfg = &field.cfg_attrs;
        quote! { #(#cfg)* #ident: ::core::clone::Clone::clone(&self.#ident) }
    });
    let field_inits = spec.fields.iter().map(|field| {
        let storage = &field.storage_ident;
        let cfg = &field.cfg_attrs;
        quote! { #(#cfg)* #storage: ::core::clone::Clone::clone(&self.#storage) }
    });

    quote! {
        #(#cfg_attrs)*
        #expect_dep
        impl #impl_header ::core::clone::Clone for #builder_name #builder_args #where_clause {
            fn clone(&self) -> Self {
                Self {
                    #recv
                    #(#start_inits,)*
                    #(#direct_inits,)*
                    #(#field_inits,)*
                    __bok_state: ::core::marker::PhantomData,
                }
            }
        }
    }
}

fn emit_partial_eq_impl(spec: &BuilderSpec, split: &SplitGenerics) -> TokenStream {
    let state_mod = &spec.state_mod;
    let state_bound = quote! { #state_mod::State };
    let impl_header = split.impl_header(&state_bound);
    let st = split.state_ident();
    let state_ty = quote! { #st };
    let builder_args = split.builder_args(&state_ty);
    let builder_name = &spec.builder_name;
    let cfg_attrs = &spec.cfg_attrs;
    let expect_dep = expect_dep_attr(spec);
    let where_clause = trait_where_clause(spec, split, &quote! { ::core::cmp::PartialEq });

    let mut entries: Vec<(Vec<Attribute>, TokenStream)> = Vec::new();
    if spec.receiver().is_some() {
        entries.push((
            Vec::new(),
            quote! { ::core::cmp::PartialEq::eq(&self.__bok_receiver, &other.__bok_receiver) },
        ));
    }
    for field in &spec.start_fn_fields {
        let ident = &field.storage_ident;
        entries.push((
            field.cfg_attrs.clone(),
            quote! { ::core::cmp::PartialEq::eq(&self.#ident, &other.#ident) },
        ));
    }
    for field in &spec.direct_fields {
        let ident = &field.ident;
        entries.push((
            field.cfg_attrs.clone(),
            quote! { ::core::cmp::PartialEq::eq(&self.#ident, &other.#ident) },
        ));
    }
    for field in &spec.fields {
        let ident = &field.storage_ident;
        entries.push((
            field.cfg_attrs.clone(),
            quote! { ::core::cmp::PartialEq::eq(&self.#ident, &other.#ident) },
        ));
    }
    let body = if entries.is_empty() {
        quote! { let _ = other; true }
    } else if any_field_has_cfg(spec) {
        let stmts = entries.iter().map(|(cfg, check)| {
            quote! {
                #(#cfg)*
                {
                    if !#check {
                        return false;
                    }
                }
            }
        });
        quote! {
            let _ = other;
            #(#stmts)*
            true
        }
    } else {
        let checks = entries.iter().map(|(_, check)| check);
        quote! { #(#checks)&&* }
    };

    quote! {
        #(#cfg_attrs)*
        #expect_dep
        impl #impl_header ::core::cmp::PartialEq for #builder_name #builder_args #where_clause {
            fn eq(&self, other: &Self) -> bool {
                #body
            }
        }
    }
}

fn emit_eq_impl(spec: &BuilderSpec, split: &SplitGenerics) -> TokenStream {
    let state_mod = &spec.state_mod;
    let state_bound = quote! { #state_mod::State };
    let impl_header = split.impl_header(&state_bound);
    let st = split.state_ident();
    let state_ty = quote! { #st };
    let builder_args = split.builder_args(&state_ty);
    let builder_name = &spec.builder_name;
    let cfg_attrs = &spec.cfg_attrs;
    let expect_dep = expect_dep_attr(spec);
    let where_clause = trait_where_clause(spec, split, &quote! { ::core::cmp::Eq });

    quote! {
        #(#cfg_attrs)*
        #expect_dep
        impl #impl_header ::core::cmp::Eq for #builder_name #builder_args #where_clause {}
    }
}
