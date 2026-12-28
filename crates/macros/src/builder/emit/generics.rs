//! Generic splits and phantom markers for builders.

use std::collections::BTreeSet;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{GenericParam, Generics, Ident, Lifetime, WhereClause};

use crate::builder::spec::BuilderSpec;
use crate::defaults::naming;

#[derive(Clone, Copy)]
pub(super) enum PhantomScope {
    StateOnly,
    IncludeGenerics,
}

pub(crate) struct SplitGenerics {
    lifetimes: Vec<GenericParam>,
    type_params_with_bounds: Vec<GenericParam>,
    const_params: Vec<GenericParam>,
    lifetime_names: Vec<Lifetime>,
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
        let mut lifetime_names = Vec::new();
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
                    lifetime_names.push(ident.clone());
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
            lifetime_names,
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

    pub(super) fn lifetime_args(&self) -> &[TokenStream] {
        &self.lifetime_args
    }

    pub(super) fn type_args(&self) -> &[TokenStream] {
        &self.type_args
    }

    /// Places `State = Empty` after all user type and const params so default
    /// type arguments stay valid even when const generics are present.
    pub(super) fn struct_header(&self, state_mod: &Ident) -> TokenStream {
        let lts = &self.lifetimes;
        let tys = &self.type_params_with_bounds;
        let consts = &self.const_params;
        let st = &self.state_ident;
        quote! { <#(#lts,)* #(#tys,)* #(#consts,)* #st: #state_mod::State = #state_mod::Empty> }
    }

    pub(crate) fn impl_header(&self, state_bound: &TokenStream) -> TokenStream {
        let lts = &self.lifetimes;
        let tys = &self.type_params_with_bounds;
        let consts = &self.const_params;
        let st = &self.state_ident;
        quote! { <#(#lts,)* #(#tys,)* #(#consts,)* #st: #state_bound> }
    }

    pub(crate) fn builder_args(&self, state_ty: &TokenStream) -> TokenStream {
        self.builder_args_eliding(state_ty, None)
    }

    pub(super) fn builder_args_eliding(
        &self,
        state_ty: &TokenStream,
        elide: Option<&Lifetime>,
    ) -> TokenStream {
        let lts = self
            .lifetime_names
            .iter()
            .zip(&self.lifetime_args)
            .map(|(name, arg)| {
                if elide == Some(name) {
                    quote! { '_ }
                } else {
                    arg.clone()
                }
            });
        let tys = &self.type_args;
        let consts = &self.const_args;
        quote! { <#(#lts,)* #(#tys,)* #(#consts,)* #state_ty> }
    }

    pub(super) fn fn_header(&self) -> TokenStream {
        self.fn_header_without_lifetime(None)
    }

    pub(super) fn fn_header_without_lifetime(&self, skip: Option<&Lifetime>) -> TokenStream {
        let lts: Vec<&GenericParam> = self
            .lifetime_names
            .iter()
            .zip(&self.lifetimes)
            .filter(|(name, _)| skip != Some(*name))
            .map(|(_, param)| param)
            .collect();
        if lts.is_empty() && self.type_params_with_bounds.is_empty() && self.const_params.is_empty()
        {
            return TokenStream::new();
        }
        let tys = &self.type_params_with_bounds;
        let consts = &self.const_params;
        quote! { <#(#lts,)* #(#tys,)* #(#consts,)*> }
    }

    /// Builds `+ use<...>` captures for `async` finish methods.
    /// Lists all user params and the state param.
    pub(super) fn use_capture_bound(&self) -> TokenStream {
        let lts = &self.lifetime_args;
        let tys = &self.type_args;
        let consts = &self.const_args;
        let st = &self.state_ident;
        quote! { + use<#(#lts,)* #(#tys,)* #(#consts,)* #st> }
    }

    pub(super) fn phantom_state_ty(&self, scope: PhantomScope) -> TokenStream {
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
    let base = naming::STATE_PARAM;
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
