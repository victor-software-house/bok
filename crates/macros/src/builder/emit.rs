//! Emit builder struct, `Debug`, entrypoints, and finish methods.

use std::collections::BTreeSet;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{GenericParam, Generics, Ident, Result, ReturnType, WhereClause};

use super::setters::emit_field_setter_block;
use super::spec::{
    BuilderFieldSpec, BuilderSpec, BuilderTarget, DirectFieldSpec, FieldRequirement, FreeFnTarget,
    ImplMethodTarget, ReceiverSpec, StructTarget,
};
use super::state_mod::emit_state_mod;
use crate::attr::DefaultFallback;
use crate::defaults::MacroDefaults;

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
    let state_module = emit_state_mod(spec);
    let builder_struct = emit_builder_struct(spec);
    let debug_impl = emit_debug_impl(spec);

    let mut setter_blocks = Vec::with_capacity(spec.fields.len());
    for field in &spec.fields {
        if !field.is_skipped() {
            setter_blocks.push(emit_field_setter_block(spec, field)?);
        }
    }

    let finish_block = emit_finish_block(spec);

    Ok(quote! {
        #state_module
        #builder_struct
        #debug_impl
        #(#setter_blocks)*
        #finish_block
    })
}

#[derive(Clone, Copy)]
enum PhantomScope {
    StateOnly,
    IncludeGenerics,
}

pub(crate) struct SplitGenerics {
    lifetimes: Vec<GenericParam>,
    type_params_with_bounds: Vec<GenericParam>,
    const_params: Vec<GenericParam>,
    lifetime_args: Vec<TokenStream>,
    type_args: Vec<TokenStream>,
    const_args: Vec<TokenStream>,
    state_ident: Ident,
    pub(crate) where_clause: Option<WhereClause>,
}

impl SplitGenerics {
    pub(crate) fn for_spec(spec: &BuilderSpec) -> Self {
        Self::from_generics(&spec.generics)
    }

    pub(crate) fn from_generics(generics: &Generics) -> Self {
        let mut lifetimes = Vec::new();
        let mut type_params_with_bounds = Vec::new();
        let mut const_params = Vec::new();
        let mut lifetime_args = Vec::new();
        let mut type_args = Vec::new();
        let mut const_args = Vec::new();
        let mut used_names = BTreeSet::new();

        for param in &generics.params {
            match param {
                GenericParam::Lifetime(lt) => {
                    let mut cleaned = lt.clone();
                    cleaned.attrs.clear();
                    lifetimes.push(GenericParam::Lifetime(cleaned));
                    let ident = &lt.lifetime;
                    lifetime_args.push(quote! { #ident });
                }
                GenericParam::Type(ty_param) => {
                    let mut cleaned = ty_param.clone();
                    cleaned.attrs.clear();
                    cleaned.default = None;
                    used_names.insert(ty_param.ident.to_string());
                    type_params_with_bounds.push(GenericParam::Type(cleaned));
                    let ident = &ty_param.ident;
                    type_args.push(quote! { #ident });
                }
                GenericParam::Const(const_param) => {
                    let mut cleaned = const_param.clone();
                    cleaned.attrs.clear();
                    cleaned.default = None;
                    used_names.insert(const_param.ident.to_string());
                    const_params.push(GenericParam::Const(cleaned));
                    let ident = &const_param.ident;
                    const_args.push(quote! { #ident });
                }
            }
        }

        let state_ident = pick_state_ident(&used_names);

        Self {
            lifetimes,
            type_params_with_bounds,
            const_params,
            lifetime_args,
            type_args,
            const_args,
            state_ident,
            where_clause: generics.where_clause.clone(),
        }
    }

    pub(crate) fn state_ident(&self) -> &Ident {
        &self.state_ident
    }

    pub(crate) fn struct_header(&self, state_mod: &Ident) -> TokenStream {
        let lts = &self.lifetimes;
        let tys = &self.type_params_with_bounds;
        let consts = &self.const_params;
        let st = &self.state_ident;
        let state_param = if consts.is_empty() {
            quote! { #st: #state_mod::State = #state_mod::Empty }
        } else {
            quote! { #st: #state_mod::State }
        };
        quote! { <#(#lts,)* #(#tys,)* #state_param #(, #consts)*> }
    }

    pub(crate) fn impl_header(&self, state_bound: &TokenStream) -> TokenStream {
        let lts = &self.lifetimes;
        let tys = &self.type_params_with_bounds;
        let consts = &self.const_params;
        let st = &self.state_ident;
        quote! { <#(#lts,)* #(#tys,)* #st: #state_bound #(, #consts)*> }
    }

    pub(crate) fn builder_args(&self, state_ty: &TokenStream) -> TokenStream {
        let lts = &self.lifetime_args;
        let tys = &self.type_args;
        let consts = &self.const_args;
        quote! { <#(#lts,)* #(#tys,)* #state_ty #(, #consts)*> }
    }

    fn fn_header(&self) -> TokenStream {
        if self.lifetimes.is_empty()
            && self.type_params_with_bounds.is_empty()
            && self.const_params.is_empty()
        {
            return TokenStream::new();
        }
        let lts = &self.lifetimes;
        let tys = &self.type_params_with_bounds;
        let consts = &self.const_params;
        quote! { <#(#lts,)* #(#tys,)* #(#consts,)*> }
    }

    fn phantom_state_ty(&self, scope: PhantomScope) -> TokenStream {
        let st = &self.state_ident;
        match scope {
            PhantomScope::StateOnly => quote! { fn() -> #st },
            PhantomScope::IncludeGenerics
                if self.lifetime_args.is_empty() && self.type_args.is_empty() =>
            {
                quote! { fn() -> #st }
            }
            PhantomScope::IncludeGenerics => {
                let lt_markers = self.lifetime_args.iter().map(|lt| quote! { &#lt () });
                let ty_markers = self.type_args.iter().map(|ty| quote! { *const #ty });
                quote! { fn() -> (#(#lt_markers,)* #(#ty_markers,)* #st) }
            }
        }
    }
}

fn pick_state_ident(used: &BTreeSet<String>) -> Ident {
    let base = MacroDefaults::get().naming.state_param.as_str();
    if !used.contains(base) {
        return Ident::new(base, Span::call_site());
    }
    let mut index = 1_usize;
    loop {
        let candidate = format!("{base}{index}");
        if !used.contains(&candidate) {
            return Ident::new(&candidate, Span::call_site());
        }
        index += 1;
    }
}

fn emit_builder_struct(spec: &BuilderSpec) -> TokenStream {
    let split = SplitGenerics::for_spec(spec);
    let header = split.struct_header(&spec.state_mod);
    let where_clause = &split.where_clause;
    let builder_name = &spec.builder_name;
    let vis = &spec.vis;
    let cfg_attrs = &spec.cfg_attrs;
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

fn emit_debug_impl(spec: &BuilderSpec) -> TokenStream {
    let split = SplitGenerics::for_spec(spec);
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

fn emit_entrypoints(spec: &BuilderSpec) -> TokenStream {
    let split = SplitGenerics::for_spec(spec);
    let builder_name = &spec.builder_name;
    let state_mod = &spec.state_mod;
    let vis = &spec.vis;
    let cfg_attrs = &spec.cfg_attrs;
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

fn emit_impl_start_method(spec: &BuilderSpec) -> TokenStream {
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

fn extract_field_expr(spec: &BuilderSpec, field: &BuilderFieldSpec, st: &Ident) -> TokenStream {
    let storage = &field.storage_ident;
    let slot = &field.slot_ident;
    let state_mod = &spec.state_mod;
    let crate_path = &spec.crate_path;
    match &field.requirement {
        FieldRequirement::Required => quote! {
            <#st::#slot as #crate_path::state::AssignedSlot<#state_mod::members::#slot>>::into_value(
                self.#storage
            )
        },
        FieldRequirement::OptionNone => quote! {
            <#st::#slot as #crate_path::state::FieldSlot>::into_option(self.#storage).flatten()
        },
        FieldRequirement::BoolFalse => quote! {
            <#st::#slot as #crate_path::state::FieldSlot>::into_option(self.#storage)
                .unwrap_or(false)
        },
        FieldRequirement::TraitDefault => quote! {
            <#st::#slot as #crate_path::state::FieldSlot>::into_option(self.#storage)
                .unwrap_or_default()
        },
        FieldRequirement::DefaultExpr(fallback) => quote! {
            <#st::#slot as #crate_path::state::FieldSlot>::into_option(self.#storage)
                .unwrap_or_else(|| #fallback)
        },
    }
}

fn emit_finish_block(spec: &BuilderSpec) -> TokenStream {
    let split = SplitGenerics::for_spec(spec);
    let state_mod = &spec.state_mod;
    let state_bound = quote! { #state_mod::State };
    let impl_header = split.impl_header(&state_bound);
    let st = split.state_ident();
    let cur_state = quote! { #st };
    let builder_args = split.builder_args(&cur_state);
    let where_clause = &split.where_clause;
    let builder_name = &spec.builder_name;
    let cfg_attrs = &spec.cfg_attrs;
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

    let method_body = match &spec.target {
        BuilderTarget::Struct(target) => emit_struct_finish(spec, target, st, &finish_where),
        BuilderTarget::FreeFn(target) => emit_free_fn_finish(spec, target, st, &finish_where),
        BuilderTarget::ImplMethod(target) => {
            emit_impl_method_finish(spec, target, st, &finish_where)
        }
    };

    quote! {
        #(#cfg_attrs)*
        impl #impl_header #builder_name #builder_args #where_clause {
            #method_body
        }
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
    let doc = format!(" Builds [`{target_name}`].");
    let direct_extracts = spec.direct_fields.iter().map(|field| {
        let ident = &field.ident;
        quote! { #ident: self.#ident }
    });
    let field_extracts = spec.fields.iter().map(|field| {
        let ident = &field.ident;
        let expr = extract_field_expr(spec, field, st);
        quote! { #ident: #expr }
    });
    quote! {
        #[doc = #doc]
        #[must_use]
        #vis fn #finish_fn(self) -> #target_name #ty_generics #finish_where {
            #target_name {
                #(#direct_extracts,)*
                #(#field_extracts,)*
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

fn return_output_tokens(return_ty: &ReturnType) -> TokenStream {
    match return_ty {
        ReturnType::Default => quote! { () },
        ReturnType::Type(_, ty) => quote! { #ty },
    }
}

fn emit_free_fn_finish(
    spec: &BuilderSpec,
    target: &FreeFnTarget,
    st: &Ident,
    finish_where: &TokenStream,
) -> TokenStream {
    let finish_fn = &spec.finish_fn;
    let vis = &spec.vis;
    let doc = format!(" Calls `{}` with the configured arguments.", target.fn_name);
    let bindings: Vec<TokenStream> = spec
        .fields
        .iter()
        .zip(&target.param_muts)
        .map(|(field, is_mut)| {
            let ident = &field.ident;
            let ty = &field.ty;
            let expr = extract_field_expr(spec, field, st);
            let mut_kw = is_mut.then(|| quote! { mut });
            quote! { let #mut_kw #ident: #ty = #expr; }
        })
        .collect();
    let safety = &target.safety;
    let return_ty = &target.return_ty;
    let must_use = &target.must_use;
    let body_attrs = &target.body_attrs;
    let body_stmts = &target.body_stmts;
    if target.asyncness.is_some() {
        let output_ty = return_output_tokens(return_ty);
        quote! {
            #[doc = #doc]
            #(#body_attrs)*
            #must_use
            #vis #safety fn #finish_fn(self) -> impl ::core::future::Future<Output = #output_ty> #finish_where {
                #(#bindings)*
                async move {
                    #(#body_stmts)*
                }
            }
        }
    } else {
        quote! {
            #[doc = #doc]
            #(#body_attrs)*
            #must_use
            #vis #safety fn #finish_fn(self) #return_ty #finish_where {
                #(#bindings)*
                #(#body_stmts)*
            }
        }
    }
}

fn emit_impl_method_finish(
    spec: &BuilderSpec,
    target: &ImplMethodTarget,
    st: &Ident,
    finish_where: &TokenStream,
) -> TokenStream {
    let finish_fn = &spec.finish_fn;
    let vis = &spec.vis;
    let self_ty = &target.self_ty;
    let call_fn_name = &target.call_fn_name;
    let doc = format!(
        " Calls `{}` with the configured arguments.",
        target.method_name
    );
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
    let turbofish = if turbofish_args.is_empty() {
        TokenStream::new()
    } else {
        quote! { ::<#(#turbofish_args),*> }
    };
    let mut call_args = Vec::new();
    if target.receiver.is_some() {
        call_args.push(quote! { self.__bok_receiver });
    }
    if !spec.fields.is_empty() {
        let extracts: Vec<TokenStream> = spec
            .fields
            .iter()
            .map(|field| extract_field_expr(spec, field, st))
            .collect();
        call_args.push(quote! { (#(#extracts,)*) });
    }
    let safety = &target.safety;
    let return_ty = &target.return_ty;
    let must_use = &target.must_use;
    if target.asyncness.is_some() {
        let output_ty = return_output_tokens(return_ty);
        quote! {
            #[doc = #doc]
            #must_use
            #vis #safety fn #finish_fn(self) -> impl ::core::future::Future<Output = #output_ty> #finish_where {
                <#self_ty>::#call_fn_name #turbofish (#(#call_args),*)
            }
        }
    } else {
        quote! {
            #[doc = #doc]
            #must_use
            #vis #safety fn #finish_fn(self) #return_ty #finish_where {
                <#self_ty>::#call_fn_name #turbofish (#(#call_args),*)
            }
        }
    }
}
