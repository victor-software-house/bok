//! Delegate methods and trait bridges for `impl` builders.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Attribute, FnArg, Generics, Ident, ImplItemFn, Path, Receiver, Type};

use crate::{
    attr::ConstMode,
    builder::spec::{BuilderFieldSpec, FieldRequirement, StartFnFieldSpec},
};

pub(super) struct CallFnParts {
    pub(super) sig_only: TokenStream,
    pub(super) full_fn: TokenStream,
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal helper assembling the hidden call delegate method"
)]
pub(super) fn build_call_fn_parts(
    original: &ImplItemFn,
    call_fn_name: &Ident,
    call_generics: &Generics,
    desugared_tys: &[Type],
    start_fn_fields: &[StartFnFieldSpec],
    fields: &[BuilderFieldSpec],
    cfg_attrs: &[Attribute],
    call_attrs: &[Attribute],
    body_attrs: &[Attribute],
    const_mode: ConstMode,
) -> CallFnParts {
    let mut recv_arg: Option<Receiver> = None;
    let mut tuple_pats = Vec::new();
    let mut tuple_tys = Vec::new();
    let mut default_stmts = Vec::new();
    let mut param_index = 0_usize;

    for input in &original.sig.inputs {
        match input {
            FnArg::Receiver(recv) => {
                let mut clean = recv.clone();
                clean.attrs.retain(|attr| !attr.path().is_ident("bok"));
                recv_arg = Some(clean);
            }
            FnArg::Typed(pat_ty) => {
                let cur_idx = param_index;
                param_index += 1;
                let ty = desugared_tys
                    .get(cur_idx)
                    .unwrap_or_else(|| pat_ty.ty.as_ref());
                let field_spec = fields.iter().find(|f| f.param_index == cur_idx);
                let _start_spec = start_fn_fields.iter().find(|f| f.param_index == cur_idx);
                let pat = pat_ty.pat.as_ref();

                if let Some(FieldRequirement::DefaultExpr(fallback)) =
                    field_spec.map(|spec| &spec.requirement)
                {
                    let opt_arg = format_ident!("__bok_opt_{cur_idx}");
                    tuple_pats.push(quote! { #opt_arg });
                    tuple_tys.push(quote! { ::core::option::Option<#ty> });
                    default_stmts.push(quote! {
                        let #pat: #ty = match #opt_arg {
                            ::core::option::Option::Some(value) => value,
                            ::core::option::Option::None => #fallback,
                        };
                    });
                } else {
                    tuple_pats.push(quote! { #pat });
                    tuple_tys.push(quote! { #ty });
                }
            }
        }
    }

    let ckw = if const_mode.is_const() {
        quote! { const }
    } else {
        TokenStream::new()
    };
    let asyncness = original.sig.asyncness;
    let safety = &original.sig.safety;
    let where_clause = &call_generics.where_clause;
    let output = &original.sig.output;
    let body_stmts = &original.block.stmts;

    let mut sig_params = Vec::new();
    let mut def_params = Vec::new();
    if let Some(recv) = recv_arg {
        sig_params.push(quote! { #recv });
        def_params.push(quote! { #recv });
    }
    if !tuple_pats.is_empty() {
        sig_params.push(quote! { __bok_args: (#(#tuple_tys,)*) });
        def_params.push(quote! { (#(#tuple_pats,)*): (#(#tuple_tys,)*) });
    }

    let sig_only = quote! {
        #(#cfg_attrs)*
        #ckw #asyncness #safety fn #call_fn_name #call_generics(#(#sig_params),*) #output #where_clause;
    };
    let full_fn = quote! {
        #(#cfg_attrs)*
        #(#call_attrs)*
        #(#body_attrs)*
        #[doc(hidden)]
        #ckw #asyncness #safety fn #call_fn_name #call_generics(#(#def_params),*) #output #where_clause {
            #(#default_stmts)*
            #(#body_stmts)*
        }
    };
    CallFnParts { sig_only, full_fn }
}

pub(super) fn emit_trait_call_bridge(
    self_ty: &Type,
    trait_path: &Path,
    call_trait: &Ident,
    impl_generics: &Generics,
    cfg_attrs: &[Attribute],
    parts: &CallFnParts,
) -> TokenStream {
    let (ig, ty_generics, where_clause) = impl_generics.split_for_impl();
    let sig_only = &parts.sig_only;
    let full_fn = &parts.full_fn;
    quote! {
        #(#cfg_attrs)*
        #[doc(hidden)]
        trait #call_trait #ig: #trait_path #where_clause {
            #sig_only
        }

        #(#cfg_attrs)*
        impl #ig #call_trait #ty_generics for #self_ty #where_clause {
            #full_fn
        }
    }
}
