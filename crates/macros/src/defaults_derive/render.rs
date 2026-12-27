//! Renders `Default`, `const` defaults, and named preset constructors for
//! `#[derive(Defaults)]`.

use std::collections::BTreeSet;

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Attribute, DeriveInput};

use super::ResolvedPreset;
use crate::attr::{
    ConstMode, DefaultImplMode, deprecated_attrs, emit_dep_track, expect_deprecated_attr,
};
use crate::config::CrateConfig;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RuntimeFnPolicy {
    Emit,
    Omit,
}

pub(super) struct RenderedPreset<'a> {
    pub(super) spec: &'a ResolvedPreset,
    pub(super) field_inits: Vec<TokenStream>,
}

pub(super) fn emit_impls(
    parsed: &DeriveInput,
    config: &CrateConfig,
    presets: &[RenderedPreset<'_>],
) -> TokenStream {
    let deprecated = deprecated_attrs(&parsed.attrs);
    let expect_dep = expect_deprecated_attr(&deprecated);
    let config_track = config.dep_track();

    let mut seen_files = BTreeSet::new();
    let mut file_tracks = Vec::new();
    for preset in presets {
        if seen_files.insert(preset.spec.file_rel.as_str()) {
            file_tracks.push(emit_dep_track(&preset.spec.file_rel));
        }
    }

    let ctor_items: Vec<TokenStream> = presets
        .iter()
        .map(|preset| emit_preset_members(preset, &deprecated))
        .filter(|tokens| !tokens.is_empty())
        .collect();

    let name = &parsed.ident;
    let (impl_generics, ty_generics, where_clause) = parsed.generics.split_for_impl();
    let ctor_block = if ctor_items.is_empty() {
        TokenStream::new()
    } else {
        quote! {
            #expect_dep
            impl #impl_generics #name #ty_generics #where_clause {
                #(#ctor_items)*
            }
        }
    };

    let default_impl = presets
        .iter()
        .find(|preset| preset.spec.default_impl == DefaultImplMode::Emit)
        .map_or_else(TokenStream::new, |preset| {
            emit_default_impl(parsed, preset, expect_dep.as_ref())
        });

    quote! {
        #config_track
        #(#file_tracks)*
        #ctor_block
        #default_impl
    }
}

fn emit_preset_members(preset: &RenderedPreset<'_>, deprecated: &[Attribute]) -> TokenStream {
    let spec = preset.spec;
    let vis = &spec.vis;
    let const_name = &spec.const_name;
    let fn_name = &spec.fn_name;
    let field_inits = &preset.field_inits;
    let source_desc = spec.section.as_ref().map_or_else(
        || format!("`{}`", spec.file_rel),
        |(section, _)| format!("section `{section}` of `{}`", spec.file_rel),
    );
    match (spec.const_mode, spec.runtime_fn) {
        (ConstMode::Const, _) => {
            let const_doc = format!(" Compile-time defaults loaded from {source_desc}.");
            let fn_doc = format!(" Returns compile-time defaults loaded from {source_desc}.");
            quote! {
                #[doc = #const_doc]
                #(#deprecated)*
                #vis const #const_name: Self = Self {
                    #(#field_inits,)*
                };

                #[doc = #fn_doc]
                #(#deprecated)*
                #[must_use]
                #vis const fn #fn_name() -> Self {
                    Self::#const_name
                }
            }
        }
        (ConstMode::Runtime, RuntimeFnPolicy::Emit) => {
            let fn_doc = format!(" Returns defaults loaded from {source_desc}.");
            quote! {
                #[doc = #fn_doc]
                #(#deprecated)*
                #[must_use]
                #vis fn #fn_name() -> Self {
                    Self {
                        #(#field_inits,)*
                    }
                }
            }
        }
        (ConstMode::Runtime, RuntimeFnPolicy::Omit) => TokenStream::new(),
    }
}

fn emit_default_impl(
    parsed: &DeriveInput,
    preset: &RenderedPreset<'_>,
    expect_dep: Option<&TokenStream>,
) -> TokenStream {
    let name = &parsed.ident;
    let spec = preset.spec;
    let const_name = &spec.const_name;
    let fn_name = &spec.fn_name;
    let field_inits = &preset.field_inits;
    let (impl_generics, ty_generics, where_clause) = parsed.generics.split_for_impl();
    match (spec.const_mode, spec.runtime_fn) {
        (ConstMode::Const, _) => quote! {
            #expect_dep
            impl #impl_generics ::core::default::Default for #name #ty_generics #where_clause {
                fn default() -> Self {
                    Self::#const_name
                }
            }
        },
        (ConstMode::Runtime, RuntimeFnPolicy::Emit) => quote! {
            #expect_dep
            impl #impl_generics ::core::default::Default for #name #ty_generics #where_clause {
                fn default() -> Self {
                    Self::#fn_name()
                }
            }
        },
        (ConstMode::Runtime, RuntimeFnPolicy::Omit) => quote! {
            #expect_dep
            impl #impl_generics ::core::default::Default for #name #ty_generics #where_clause {
                fn default() -> Self {
                    Self {
                        #(#field_inits,)*
                    }
                }
            }
        },
    }
}
