//! Finish code for builders.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{GenericParam, Ident, Pat, ReturnType, Safety};

use super::super::spec::{
    BuilderFieldSpec, BuilderSpec, BuilderTarget, FieldRequirement, FreeFnTarget, ImplMethodTarget,
    StartFnFieldSpec, StructTarget,
};
use super::generics::SplitGenerics;
use crate::attr::ParamMut;

pub(super) fn emit_finish_method(spec: &BuilderSpec, split: &SplitGenerics) -> TokenStream {
    let state_mod = &spec.state_mod;
    let st = split.state_ident();
    let crate_path = &spec.crate_path;
    let required_bounds: Vec<TokenStream> = spec
        .fields
        .iter()
        .filter(|field| field.is_required())
        .map(|field| {
            let slot = &field.slot_ident;
            quote! { #st::#slot: #crate_path::state::AssignedSlot<#state_mod::members::#slot> }
        })
        .collect();
    let finish_where = if required_bounds.is_empty() {
        TokenStream::new()
    } else {
        quote! { where #(#required_bounds,)* }
    };

    match &spec.target {
        BuilderTarget::Struct(target) => emit_struct_finish(spec, target, st, &finish_where),
        BuilderTarget::FreeFn(target) => emit_free_fn_finish(spec, target, split, &finish_where),
        BuilderTarget::ImplMethod(target) => {
            emit_impl_method_finish(spec, target, split, &finish_where)
        }
    }
}

fn extract_field_expr(spec: &BuilderSpec, field: &BuilderFieldSpec, st: &Ident) -> TokenStream {
    let storage = &field.storage_ident;
    let slot = &field.slot_ident;
    let state_mod = &spec.state_mod;
    let crate_path = &spec.crate_path;
    if spec.const_mode.is_const() {
        return match &field.requirement {
            FieldRequirement::Required => quote! {
                #crate_path::state::const_unwrap(self.#storage)
            },
            FieldRequirement::OptionNone => quote! {
                match self.#storage {
                    ::core::option::Option::Some(value) => value,
                    ::core::option::Option::None => ::core::option::Option::None,
                }
            },
            FieldRequirement::BoolFalse => quote! {
                match self.#storage {
                    ::core::option::Option::Some(value) => value,
                    ::core::option::Option::None => false,
                }
            },
            FieldRequirement::DefaultExpr(fallback) => quote! {
                match self.#storage {
                    ::core::option::Option::Some(value) => value,
                    ::core::option::Option::None => #fallback,
                }
            },
            FieldRequirement::TraitDefault => quote! {
                ::core::option::Option::unwrap_or_default(self.#storage)
            },
        };
    }

    match &field.requirement {
        FieldRequirement::Required => quote! {
            <#st::#slot as #crate_path::state::AssignedSlot<#state_mod::members::#slot>>::into_value(
                self.#storage
            )
        },
        FieldRequirement::OptionNone => quote! {
            ::core::option::Option::flatten(
                <#st::#slot as #crate_path::state::FieldSlot>::into_option(self.#storage)
            )
        },
        FieldRequirement::BoolFalse => quote! {
            ::core::option::Option::unwrap_or(
                <#st::#slot as #crate_path::state::FieldSlot>::into_option(self.#storage),
                false
            )
        },
        FieldRequirement::TraitDefault => quote! {
            ::core::option::Option::unwrap_or_default(
                <#st::#slot as #crate_path::state::FieldSlot>::into_option(self.#storage)
            )
        },
        FieldRequirement::DefaultExpr(fallback) => quote! {
            match <#st::#slot as #crate_path::state::FieldSlot>::into_option(self.#storage) {
                ::core::option::Option::Some(value) => value,
                ::core::option::Option::None => #fallback,
            }
        },
    }
}

fn emit_struct_finish(
    spec: &BuilderSpec,
    target: &StructTarget,
    st: &Ident,
    finish_where: &TokenStream,
) -> TokenStream {
    let target_name = &target.target_name;
    let (_, ty_generics, _) = spec.generics.split_for_impl();
    let finish_fn = &spec.finish_fn;
    let vis = &spec.vis;
    let ckw = if spec.const_mode.is_const() {
        quote! { const }
    } else {
        TokenStream::new()
    };
    let doc = format!(" Builds [`{target_name}`].");
    let start_extracts = spec.start_fn_fields.iter().map(|field| {
        let ident = &field.ident;
        let storage = &field.storage_ident;
        let cfg = &field.cfg_attrs;
        quote! { #(#cfg)* #ident: self.#storage }
    });
    let direct_extracts = spec.direct_fields.iter().map(|field| {
        let ident = &field.ident;
        let cfg = &field.cfg_attrs;
        quote! { #(#cfg)* #ident: self.#ident }
    });
    let field_extracts = spec.fields.iter().map(|field| {
        let ident = &field.ident;
        let cfg = &field.cfg_attrs;
        let expr = extract_field_expr(spec, field, st);
        quote! { #(#cfg)* #ident: #expr }
    });
    quote! {
        #[doc = #doc]
        #[must_use]
        #vis #ckw fn #finish_fn(self) -> #target_name #ty_generics #finish_where {
            #target_name {
                #(#start_extracts,)*
                #(#direct_extracts,)*
                #(#field_extracts,)*
            }
        }
    }
}

fn return_output_tokens(return_ty: &ReturnType) -> TokenStream {
    match return_ty {
        ReturnType::Default => quote! { () },
        ReturnType::Type(_, ty) => quote! { #ty },
    }
}

fn param_binding_lhs(field_pat: Option<&Pat>, ident: &Ident, param_mut: ParamMut) -> TokenStream {
    field_pat.map_or_else(
        || {
            let mut_kw = (param_mut == ParamMut::Mutable).then(|| quote! { mut });
            quote! { #mut_kw #ident }
        },
        |pat| quote! { #pat },
    )
}

enum OrderedParam<'a> {
    StartFn(&'a StartFnFieldSpec),
    Field(&'a BuilderFieldSpec),
}

fn ordered_params(spec: &BuilderSpec) -> Vec<OrderedParam<'_>> {
    let mut items: Vec<(usize, OrderedParam<'_>)> = spec
        .start_fn_fields
        .iter()
        .map(|f| (f.param_index, OrderedParam::StartFn(f)))
        .chain(
            spec.fields
                .iter()
                .map(|f| (f.param_index, OrderedParam::Field(f))),
        )
        .collect();
    items.sort_by_key(|(idx, _)| *idx);
    items.into_iter().map(|(_, item)| item).collect()
}

fn emit_free_fn_finish(
    spec: &BuilderSpec,
    target: &FreeFnTarget,
    split: &SplitGenerics,
    finish_where: &TokenStream,
) -> TokenStream {
    let st = split.state_ident();
    let finish_fn = &spec.finish_fn;
    let vis = &spec.vis;
    let ckw = if spec.const_mode.is_const() {
        quote! { const }
    } else {
        TokenStream::new()
    };
    let doc = format!(" Calls `{}` with the configured arguments.", target.fn_name);
    let safety = &target.safety;
    let return_ty = &target.return_ty;
    let must_use = &target.must_use;
    let call_attrs = &target.call_attrs;
    let body_attrs = &target.body_attrs;
    let body_stmts = &target.body_stmts;
    let params = ordered_params(spec);

    if target.asyncness.is_some() {
        let output_ty = return_output_tokens(return_ty);
        let use_capture = split.use_capture_bound();
        let crate_path = &spec.crate_path;
        let mut pre_bindings = Vec::with_capacity(params.len());
        let mut async_bindings = Vec::new();
        for item in params {
            match item {
                OrderedParam::StartFn(field) => {
                    let lhs = param_binding_lhs(field.pat.as_ref(), &field.ident, field.param_mut);
                    let ty = &field.ty;
                    let storage = &field.storage_ident;
                    pre_bindings.push(quote! { let #lhs: #ty = self.#storage; });
                }
                OrderedParam::Field(field) => {
                    let lhs = param_binding_lhs(field.pat.as_ref(), &field.ident, field.param_mut);
                    let ty = &field.ty;
                    if let FieldRequirement::DefaultExpr(fallback) = &field.requirement {
                        let storage = &field.storage_ident;
                        let slot = &field.slot_ident;
                        let opt_var = format_ident!("__bok_opt_{}", field.ident);
                        pre_bindings.push(quote! {
                            let #opt_var: ::core::option::Option<#ty> =
                                <#st::#slot as #crate_path::state::FieldSlot>::into_option(self.#storage);
                        });
                        async_bindings.push(quote! {
                            let #lhs: #ty = match #opt_var {
                                ::core::option::Option::Some(value) => value,
                                ::core::option::Option::None => #fallback,
                            };
                        });
                    } else {
                        let expr = extract_field_expr(spec, field, st);
                        pre_bindings.push(quote! { let #lhs: #ty = #expr; });
                    }
                }
            }
        }
        quote! {
            #[doc = #doc]
            #(#call_attrs)*
            #(#body_attrs)*
            #must_use
            #vis #safety fn #finish_fn(self) -> impl ::core::future::Future<Output = #output_ty> #use_capture #finish_where {
                #(#pre_bindings)*
                async move {
                    #(#async_bindings)*
                    #(#body_stmts)*
                }
            }
        }
    } else {
        let bindings: Vec<TokenStream> = params
            .into_iter()
            .map(|item| match item {
                OrderedParam::StartFn(field) => {
                    let lhs = param_binding_lhs(field.pat.as_ref(), &field.ident, field.param_mut);
                    let ty = &field.ty;
                    let storage = &field.storage_ident;
                    quote! { let #lhs: #ty = self.#storage; }
                }
                OrderedParam::Field(field) => {
                    let lhs = param_binding_lhs(field.pat.as_ref(), &field.ident, field.param_mut);
                    let ty = &field.ty;
                    let expr = extract_field_expr(spec, field, st);
                    quote! { let #lhs: #ty = #expr; }
                }
            })
            .collect();
        quote! {
            #[doc = #doc]
            #(#call_attrs)*
            #(#body_attrs)*
            #must_use
            #vis #ckw #safety fn #finish_fn(self) #return_ty #finish_where {
                #(#bindings)*
                #(#body_stmts)*
            }
        }
    }
}

fn emit_impl_method_finish(
    spec: &BuilderSpec,
    target: &ImplMethodTarget,
    split: &SplitGenerics,
    finish_where: &TokenStream,
) -> TokenStream {
    let st = split.state_ident();
    let finish_fn = &spec.finish_fn;
    let vis = &spec.vis;
    let ckw = if spec.const_mode.is_const() {
        quote! { const }
    } else {
        TokenStream::new()
    };
    let self_ty = &target.self_ty;
    let call_fn_name = &target.call_fn_name;
    let doc = format!(
        " Calls `{}` with the configured arguments.",
        target.method_name
    );
    let turbofish = build_method_turbofish(target);
    let call_args = build_impl_call_args(spec, target, st);
    let safety = &target.safety;
    let return_ty = &target.return_ty;
    let must_use = &target.must_use;
    let call_attrs = &target.call_attrs;
    let raw_call = target.call_trait_name.as_ref().map_or_else(
        || quote! { <#self_ty>::#call_fn_name #turbofish (#(#call_args),*) },
        |trait_ident| {
            let (_, impl_ty_generics, _) = target.impl_generics.split_for_impl();
            quote! { <#self_ty as #trait_ident #impl_ty_generics>::#call_fn_name #turbofish (#(#call_args),*) }
        },
    );
    let call_expr = if matches!(safety, Safety::Unsafe(_)) {
        quote! { unsafe { #raw_call } }
    } else {
        raw_call
    };

    if target.asyncness.is_some() {
        let output_ty = return_output_tokens(return_ty);
        let use_capture = split.use_capture_bound();
        quote! {
            #[doc = #doc]
            #(#call_attrs)*
            #must_use
            #vis #safety fn #finish_fn(self) -> impl ::core::future::Future<Output = #output_ty> #use_capture #finish_where {
                #call_expr
            }
        }
    } else {
        quote! {
            #[doc = #doc]
            #(#call_attrs)*
            #must_use
            #vis #ckw #safety fn #finish_fn(self) #return_ty #finish_where {
                #call_expr
            }
        }
    }
}

fn build_method_turbofish(target: &ImplMethodTarget) -> TokenStream {
    let turbofish_args: Vec<TokenStream> = target
        .method_generics
        .params
        .iter()
        .filter_map(|param| match param {
            GenericParam::Lifetime(_) => None,
            GenericParam::Type(ty_param) => {
                let ident = &ty_param.ident;
                Some(quote! { #ident })
            }
            GenericParam::Const(const_param) => {
                let ident = &const_param.ident;
                Some(quote! { #ident })
            }
        })
        .collect();
    if turbofish_args.is_empty() {
        TokenStream::new()
    } else {
        quote! { ::<#(#turbofish_args),*> }
    }
}

fn build_impl_call_args(
    spec: &BuilderSpec,
    target: &ImplMethodTarget,
    st: &Ident,
) -> Vec<TokenStream> {
    let crate_path = &spec.crate_path;
    let mut call_args = Vec::new();
    if target.receiver.is_some() {
        call_args.push(quote! { self.__bok_receiver });
    }
    let params = ordered_params(spec);
    if !params.is_empty() {
        let extracts: Vec<TokenStream> = params
            .into_iter()
            .map(|item| match item {
                OrderedParam::StartFn(field) => {
                    let storage = &field.storage_ident;
                    quote! { self.#storage }
                }
                OrderedParam::Field(field) => {
                    if matches!(field.requirement, FieldRequirement::DefaultExpr(_)) {
                        let storage = &field.storage_ident;
                        if spec.const_mode.is_const() {
                            quote! { self.#storage }
                        } else {
                            let slot = &field.slot_ident;
                            quote! {
                                <#st::#slot as #crate_path::state::FieldSlot>::into_option(self.#storage)
                            }
                        }
                    } else {
                        extract_field_expr(spec, field, st)
                    }
                }
            })
            .collect();
        call_args.push(quote! { (#(#extracts,)*) });
    }
    call_args
}
