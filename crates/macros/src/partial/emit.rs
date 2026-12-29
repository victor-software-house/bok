//! Code emission for `#[derive(bok::Partial)]`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{DeriveInput, Ident, ImplGenerics, TypeGenerics, WhereClause};

use super::parse::{PartialFieldShape, PartialFieldSpec, PartialStructOptions};
use crate::{
    attr::{DefaultImplMode, expect_deprecated_attr},
    config::CrateConfig,
};

/// Renders the companion `Partial<Name>` struct and its overlay methods.
pub(super) fn emit_partial(
    parsed: &DeriveInput,
    opts: &PartialStructOptions,
    specs: &[PartialFieldSpec],
    config: &CrateConfig,
) -> TokenStream {
    let target_name = &parsed.ident;
    let partial_name = &opts.struct_name;
    let vis = &opts.vis;
    let generics = &parsed.generics;
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();

    let struct_doc = format!(" Partial overlay for [`{target_name}`].");
    let derive_attr = (!opts.derives.is_empty()).then(|| {
        let derives = &opts.derives;
        quote! { #[derive(#(#derives),*)] }
    });
    let extra_attrs = &opts.extra_attrs;
    let struct_deprecated = &opts.deprecated_attrs;
    let target_expect_dep = expect_deprecated_attr(struct_deprecated);
    let any_deprecated =
        !struct_deprecated.is_empty() || specs.iter().any(|spec| !spec.deprecated_attrs.is_empty());
    let expect_dep = any_deprecated.then(|| {
        target_expect_dep.clone().unwrap_or_else(|| {
            quote! { #[expect(deprecated, reason = "generated partial impl for deprecated field")] }
        })
    });

    let field_defs = specs.iter().map(emit_field_def);
    let default_impl = match opts.default_impl {
        DefaultImplMode::Emit => emit_default_impl(
            partial_name,
            &impl_generics,
            &ty_generics,
            where_clause,
            expect_dep.as_ref(),
            specs,
        ),
        DefaultImplMode::Omit => TokenStream::new(),
    };

    let empty_checks = specs.iter().map(emit_non_empty_check);
    let apply_stmts = specs.iter().map(emit_apply_stmt);
    let merge_stmts = specs.iter().map(emit_merge_stmt);
    let target_param = if specs.is_empty() {
        quote! { _target }
    } else {
        quote! { target }
    };
    let other_param = if specs.is_empty() {
        quote! { _other }
    } else {
        quote! { other }
    };

    let dep_track = config.dep_track();
    let is_empty_doc =
        format!(" Returns `true` when every field in this [`{partial_name}`] is unset.");
    let apply_to_doc = " Applies every present field in `self` onto `target`.";
    let merge_mut_doc = " Merges `other` into `self`; fields present in `other` win.";
    let merge_owned_doc = " Returns `self` with `other` merged in; fields present in `other` win.";
    let apply_partial_doc = format!(" Applies a [`{partial_name}`] overlay onto `self`.");
    let with_partial_doc = format!(" Returns `self` with a [`{partial_name}`] overlay applied.");

    quote! {
        #dep_track
        #[doc = #struct_doc]
        #derive_attr
        #(#extra_attrs)*
        #(#struct_deprecated)*
        #vis struct #partial_name #generics #where_clause {
            #(#field_defs)*
        }

        #default_impl

        #expect_dep
        impl #impl_generics #partial_name #ty_generics #where_clause {
            #[doc = #is_empty_doc]
            #[must_use]
            pub fn is_empty(&self) -> bool {
                #(#empty_checks)*
                true
            }

            #[doc = #apply_to_doc]
            pub fn apply_to(self, #target_param: &mut #target_name #ty_generics) {
                #(#apply_stmts)*
            }

            #[doc = #merge_mut_doc]
            pub fn merge(&mut self, #other_param: Self) {
                #(#merge_stmts)*
            }

            #[doc = #merge_owned_doc]
            #[must_use]
            pub fn merged(mut self, other: Self) -> Self {
                self.merge(other);
                self
            }
        }

        #target_expect_dep
        impl #impl_generics #target_name #ty_generics #where_clause {
            #[doc = #apply_partial_doc]
            pub fn apply_partial(&mut self, partial: #partial_name #ty_generics) {
                partial.apply_to(self);
            }

            #[doc = #with_partial_doc]
            #[must_use]
            pub fn with_partial(mut self, partial: #partial_name #ty_generics) -> Self {
                partial.apply_to(&mut self);
                self
            }
        }
    }
}

fn emit_default_impl(
    partial_name: &Ident,
    impl_generics: &ImplGenerics<'_>,
    ty_generics: &TypeGenerics<'_>,
    where_clause: Option<&WhereClause>,
    expect_dep: Option<&TokenStream>,
    specs: &[PartialFieldSpec],
) -> TokenStream {
    let field_inits = specs.iter().map(|spec| {
        let ident = &spec.ident;
        let cfg_attrs = &spec.cfg_attrs;
        quote! {
            #(#cfg_attrs)*
            #ident: ::core::option::Option::None,
        }
    });
    quote! {
        #expect_dep
        impl #impl_generics ::core::default::Default for #partial_name #ty_generics #where_clause {
            fn default() -> Self {
                Self {
                    #(#field_inits)*
                }
            }
        }
    }
}

fn emit_field_def(spec: &PartialFieldSpec) -> TokenStream {
    let ident = &spec.ident;
    let vis = &spec.vis;
    let doc_attrs = &spec.doc_attrs;
    let cfg_attrs = &spec.cfg_attrs;
    let deprecated_attrs = &spec.deprecated_attrs;
    let extra_attrs = &spec.extra_attrs;
    let field_ty = match &spec.shape {
        PartialFieldShape::Plain(ty)
        | PartialFieldShape::FlattenedOption(ty)
        | PartialFieldShape::WrappedOption(ty)
        | PartialFieldShape::Nested(ty) => quote! { ::core::option::Option<#ty> },
    };
    quote! {
        #(#doc_attrs)*
        #(#cfg_attrs)*
        #(#deprecated_attrs)*
        #(#extra_attrs)*
        #vis #ident: #field_ty,
    }
}

fn emit_non_empty_check(spec: &PartialFieldSpec) -> TokenStream {
    let ident = &spec.ident;
    let cfg_attrs = &spec.cfg_attrs;
    match &spec.shape {
        PartialFieldShape::Nested(_) => quote! {
            #(#cfg_attrs)*
            if ::core::option::Option::as_ref(&self.#ident).is_some_and(|__bok_sub| !__bok_sub.is_empty()) {
                return false;
            }
        },
        PartialFieldShape::Plain(_)
        | PartialFieldShape::FlattenedOption(_)
        | PartialFieldShape::WrappedOption(_) => quote! {
            #(#cfg_attrs)*
            if ::core::option::Option::is_some(&self.#ident) {
                return false;
            }
        },
    }
}

fn emit_apply_stmt(spec: &PartialFieldSpec) -> TokenStream {
    let ident = &spec.ident;
    let cfg_attrs = &spec.cfg_attrs;
    match &spec.shape {
        PartialFieldShape::Plain(_) | PartialFieldShape::WrappedOption(_) => quote! {
            #(#cfg_attrs)*
            if let ::core::option::Option::Some(__bok_val) = self.#ident {
                target.#ident = __bok_val;
            }
        },
        PartialFieldShape::FlattenedOption(_) => quote! {
            #(#cfg_attrs)*
            if let ::core::option::Option::Some(__bok_val) = self.#ident {
                target.#ident = ::core::option::Option::Some(__bok_val);
            }
        },
        PartialFieldShape::Nested(_) => quote! {
            #(#cfg_attrs)*
            if let ::core::option::Option::Some(__bok_sub) = self.#ident {
                __bok_sub.apply_to(&mut target.#ident);
            }
        },
    }
}

fn emit_merge_stmt(spec: &PartialFieldSpec) -> TokenStream {
    let ident = &spec.ident;
    let cfg_attrs = &spec.cfg_attrs;
    match &spec.shape {
        PartialFieldShape::Plain(_)
        | PartialFieldShape::FlattenedOption(_)
        | PartialFieldShape::WrappedOption(_) => quote! {
            #(#cfg_attrs)*
            if let ::core::option::Option::Some(__bok_val) = other.#ident {
                self.#ident = ::core::option::Option::Some(__bok_val);
            }
        },
        PartialFieldShape::Nested(_) => quote! {
            #(#cfg_attrs)*
            match (&mut self.#ident, other.#ident) {
                (
                    ::core::option::Option::Some(__bok_existing),
                    ::core::option::Option::Some(__bok_incoming),
                ) => __bok_existing.merge(__bok_incoming),
                (__bok_slot @ ::core::option::Option::None, ::core::option::Option::Some(__bok_incoming)) => {
                    *__bok_slot = ::core::option::Option::Some(__bok_incoming);
                }
                (_, ::core::option::Option::None) => {}
            }
        },
    }
}
