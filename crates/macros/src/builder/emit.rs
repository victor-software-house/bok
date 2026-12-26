//! Emit builder struct, `Debug`, entrypoints, and `build()`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{GenericParam, Generics, Ident, Result, WhereClause};

use super::setters::emit_field_setter_block;
use super::spec::{BuilderSpec, FieldRequirement};
use super::state_mod::emit_state_mod;

/// Emits the state mod, builder struct, `Debug`, setters, and `build()`.
pub(crate) fn emit_builder(spec: &BuilderSpec<'_>) -> Result<TokenStream> {
    let state_module = emit_state_mod(spec);
    let builder_struct = emit_builder_struct(spec);
    let debug_impl = emit_debug_impl(spec);
    let entrypoints = emit_entrypoints(spec);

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
        #entrypoints
        #(#setter_blocks)*
        #finish_block
    })
}

pub(crate) struct SplitGenerics {
    lifetimes: Vec<GenericParam>,
    type_params_with_bounds: Vec<GenericParam>,
    const_params: Vec<GenericParam>,
    lifetime_args: Vec<TokenStream>,
    type_args: Vec<TokenStream>,
    const_args: Vec<TokenStream>,
    pub(crate) where_clause: Option<WhereClause>,
}

impl SplitGenerics {
    pub(crate) fn from_generics(generics: &Generics) -> Self {
        let mut lifetimes = Vec::new();
        let mut type_params_with_bounds = Vec::new();
        let mut const_params = Vec::new();
        let mut lifetime_args = Vec::new();
        let mut type_args = Vec::new();
        let mut const_args = Vec::new();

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
                    type_params_with_bounds.push(GenericParam::Type(cleaned));
                    let ident = &ty_param.ident;
                    type_args.push(quote! { #ident });
                }
                GenericParam::Const(const_param) => {
                    let mut cleaned = const_param.clone();
                    cleaned.attrs.clear();
                    cleaned.default = None;
                    const_params.push(GenericParam::Const(cleaned));
                    let ident = &const_param.ident;
                    const_args.push(quote! { #ident });
                }
            }
        }

        Self {
            lifetimes,
            type_params_with_bounds,
            const_params,
            lifetime_args,
            type_args,
            const_args,
            where_clause: generics.where_clause.clone(),
        }
    }

    pub(crate) fn struct_header(&self, state_mod: &Ident) -> TokenStream {
        let lts = &self.lifetimes;
        let tys = &self.type_params_with_bounds;
        let consts = &self.const_params;
        let state_param = if consts.is_empty() {
            quote! { S: #state_mod::State = #state_mod::Empty }
        } else {
            quote! { S: #state_mod::State }
        };
        quote! { <#(#lts,)* #(#tys,)* #state_param #(, #consts)*> }
    }

    pub(crate) fn impl_header(&self, state_bound: &TokenStream) -> TokenStream {
        let lts = &self.lifetimes;
        let tys = &self.type_params_with_bounds;
        let consts = &self.const_params;
        quote! { <#(#lts,)* #(#tys,)* S: #state_bound #(, #consts)*> }
    }

    pub(crate) fn builder_args(&self, state_ty: &TokenStream) -> TokenStream {
        let lts = &self.lifetime_args;
        let tys = &self.type_args;
        let consts = &self.const_args;
        quote! { <#(#lts,)* #(#tys,)* #state_ty #(, #consts)*> }
    }
}

fn emit_builder_struct(spec: &BuilderSpec<'_>) -> TokenStream {
    let split = SplitGenerics::from_generics(spec.generics);
    let header = split.struct_header(&spec.state_mod);
    let where_clause = &split.where_clause;
    let builder_name = &spec.builder_name;
    let vis = &spec.vis;
    let crate_path = &spec.crate_path;
    let target_name = spec.target_name;
    let doc = format!(" Typestate builder for [`{target_name}`].");

    let fields = spec.fields.iter().map(|field| {
        let ident = field.ident;
        let slot = &field.slot_ident;
        let ty = field.ty;
        quote! {
            #ident: <S::#slot as #crate_path::state::FieldSlot>::Storage<#ty>
        }
    });

    quote! {
        #[doc = #doc]
        #[must_use]
        #vis struct #builder_name #header #where_clause {
            #(#fields,)*
            _state: ::core::marker::PhantomData<fn() -> S>,
        }
    }
}

fn emit_debug_impl(spec: &BuilderSpec<'_>) -> TokenStream {
    let split = SplitGenerics::from_generics(spec.generics);
    let state_mod = &spec.state_mod;
    let state_bound = quote! { #state_mod::State };
    let impl_header = split.impl_header(&state_bound);
    let state_ty = quote! { S };
    let builder_args = split.builder_args(&state_ty);
    let where_clause = &split.where_clause;
    let builder_name = &spec.builder_name;
    let crate_path = &spec.crate_path;

    let debug_fields = spec.fields.iter().map(|field| {
        let ident = field.ident;
        let slot = &field.slot_ident;
        let ty = field.ty;
        quote! {
            .field(
                ::core::stringify!(#ident),
                &#crate_path::state::SlotDebug::<S::#slot, #ty>::new(&self.#ident),
            )
        }
    });

    quote! {
        impl #impl_header ::core::fmt::Debug for #builder_name #builder_args #where_clause {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                f.debug_struct(::core::stringify!(#builder_name))
                    #(#debug_fields)*
                    .finish()
            }
        }
    }
}

fn emit_entrypoints(spec: &BuilderSpec<'_>) -> TokenStream {
    let (impl_generics, ty_generics, where_clause) = spec.generics.split_for_impl();
    let split = SplitGenerics::from_generics(spec.generics);
    let target_name = spec.target_name;
    let builder_name = &spec.builder_name;
    let state_mod = &spec.state_mod;
    let vis = &spec.vis;
    let start_fn = &spec.start_fn;

    let empty_state = quote! { #state_mod::Empty };
    let empty_args = split.builder_args(&empty_state);
    let empty_inits = spec.fields.iter().map(|field| {
        let ident = field.ident;
        quote! { #ident: () }
    });
    let start_doc = format!(" Starts a new [`{builder_name}`] for [`{target_name}`].");

    let to_builder_method = spec.to_builder_fn.as_ref().map(|to_builder_fn| {
        let all_set_state = quote! { #state_mod::AllSet };
        let all_set_args = split.builder_args(&all_set_state);
        let move_inits = spec.fields.iter().map(|field| {
            let ident = field.ident;
            quote! { #ident: self.#ident }
        });
        let doc = format!(" Converts `self` into a pre-populated [`{builder_name}`].");
        quote! {
            #[doc = #doc]
            #[must_use]
            #vis fn #to_builder_fn(self) -> #builder_name #all_set_args {
                #builder_name {
                    #(#move_inits,)*
                    _state: ::core::marker::PhantomData,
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
                    #(#empty_inits,)*
                    _state: ::core::marker::PhantomData,
                }
            }

            #to_builder_method
        }
    }
}

fn emit_finish_block(spec: &BuilderSpec<'_>) -> TokenStream {
    let split = SplitGenerics::from_generics(spec.generics);
    let (_, ty_generics, _) = spec.generics.split_for_impl();
    let state_mod = &spec.state_mod;
    let complete_bound = quote! { #state_mod::IsComplete };
    let impl_header = split.impl_header(&complete_bound);
    let cur_state = quote! { S };
    let builder_args = split.builder_args(&cur_state);
    let where_clause = &split.where_clause;
    let builder_name = &spec.builder_name;
    let target_name = spec.target_name;
    let finish_fn = &spec.finish_fn;
    let vis = &spec.vis;
    let crate_path = &spec.crate_path;
    let doc = format!(" Builds [`{target_name}`].");

    let field_extracts = spec.fields.iter().map(|field| {
        let ident = field.ident;
        let slot = &field.slot_ident;
        let expr = match &field.requirement {
            FieldRequirement::Required => quote! {
                <S::#slot as #crate_path::state::AssignedSlot>::into_value(self.#ident)
            },
            FieldRequirement::OptionNone => quote! {
                <S::#slot as #crate_path::state::FieldSlot>::into_option(self.#ident).flatten()
            },
            FieldRequirement::BoolFalse => quote! {
                <S::#slot as #crate_path::state::FieldSlot>::into_option(self.#ident).unwrap_or(false)
            },
            FieldRequirement::TraitDefault => quote! {
                <S::#slot as #crate_path::state::FieldSlot>::into_option(self.#ident).unwrap_or_default()
            },
            FieldRequirement::DefaultExpr(fallback) => quote! {
                <S::#slot as #crate_path::state::FieldSlot>::into_option(self.#ident)
                    .unwrap_or_else(|| #fallback)
            },
        };
        quote! { #ident: #expr }
    });

    quote! {
        impl #impl_header #builder_name #builder_args #where_clause {
            #[doc = #doc]
            #[must_use]
            #vis fn #finish_fn(self) -> #target_name #ty_generics {
                #target_name {
                    #(#field_extracts,)*
                }
            }
        }
    }
}
