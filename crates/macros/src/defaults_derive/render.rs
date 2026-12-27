//! Renders `Default` and inherent constructors for `#[derive(Defaults)]`.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{Attribute, DeriveInput, Ident, Visibility};

use super::DefaultsStructOptions;
use crate::attr::{
    ConstMode, DefaultImplMode, deprecated_attrs, emit_dep_track, expect_deprecated_attr,
};
use crate::config::CrateConfig;
use crate::defaults::naming;

#[derive(Clone, Copy, PartialEq, Eq)]
enum RuntimeFnPolicy {
    Emit,
    Omit,
}

struct RenderContext<'a> {
    parsed: &'a DeriveInput,
    vis: &'a Visibility,
    deprecated: &'a [Attribute],
    file_rel: &'a str,
    mode: ConstMode,
    runtime_fn: RuntimeFnPolicy,
    default_policy: DefaultImplMode,
    const_name: Ident,
    fn_name: Ident,
    field_inits: &'a [TokenStream],
}

pub(super) fn emit_impls(
    parsed: &DeriveInput,
    struct_opts: &DefaultsStructOptions,
    config: &CrateConfig,
    file_rel: &str,
    field_inits: &[TokenStream],
) -> TokenStream {
    let vis = struct_opts.vis.get().unwrap_or(&parsed.vis);
    let deprecated = deprecated_attrs(&parsed.attrs);
    let const_name = struct_opts
        .const_name
        .get()
        .cloned()
        .unwrap_or_else(|| Ident::new(naming::DEFAULTS_CONST, Span::call_site()));
    let fn_name = struct_opts
        .fn_name
        .get()
        .cloned()
        .unwrap_or_else(|| Ident::new(naming::DEFAULTS_FN, Span::call_site()));
    let default_policy = struct_opts.default_impl;
    let runtime_fn = if default_policy == DefaultImplMode::Omit
        || struct_opts.fn_name.is_set()
        || struct_opts.is_scoped_vis()
    {
        RuntimeFnPolicy::Emit
    } else {
        RuntimeFnPolicy::Omit
    };

    let ctx = RenderContext {
        parsed,
        vis,
        deprecated: &deprecated,
        file_rel,
        mode: struct_opts.const_mode,
        runtime_fn,
        default_policy,
        const_name,
        fn_name,
        field_inits,
    };

    let config_track = config.dep_track();
    let file_track = emit_dep_track(file_rel);
    let ctor_block = emit_ctor_block(&ctx);
    let default_impl = emit_default_impl(&ctx);

    quote! {
        #config_track
        #file_track
        #ctor_block
        #default_impl
    }
}

fn emit_ctor_block(ctx: &RenderContext<'_>) -> TokenStream {
    let name = &ctx.parsed.ident;
    let vis = ctx.vis;
    let deprecated = ctx.deprecated;
    let const_name = &ctx.const_name;
    let fn_name = &ctx.fn_name;
    let field_inits = ctx.field_inits;
    let (impl_generics, ty_generics, where_clause) = ctx.parsed.generics.split_for_impl();
    let expect_dep = expect_deprecated_attr(deprecated);
    match (ctx.mode, ctx.runtime_fn) {
        (ConstMode::Const, _) => {
            let const_doc = format!(" Compile-time defaults loaded from `{}`.", ctx.file_rel);
            let fn_doc = format!(
                " Returns compile-time defaults loaded from `{}`.",
                ctx.file_rel
            );
            quote! {
                #expect_dep
                impl #impl_generics #name #ty_generics #where_clause {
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
        }
        (ConstMode::Runtime, RuntimeFnPolicy::Emit) => {
            let fn_doc = format!(" Returns defaults loaded from `{}`.", ctx.file_rel);
            quote! {
                #expect_dep
                impl #impl_generics #name #ty_generics #where_clause {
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
        }
        (ConstMode::Runtime, RuntimeFnPolicy::Omit) => TokenStream::new(),
    }
}

fn emit_default_impl(ctx: &RenderContext<'_>) -> TokenStream {
    let name = &ctx.parsed.ident;
    let expect_dep = expect_deprecated_attr(ctx.deprecated);
    let const_name = &ctx.const_name;
    let fn_name = &ctx.fn_name;
    let field_inits = ctx.field_inits;
    let (impl_generics, ty_generics, where_clause) = ctx.parsed.generics.split_for_impl();
    match (ctx.default_policy, ctx.mode, ctx.runtime_fn) {
        (DefaultImplMode::Emit, ConstMode::Const, _) => quote! {
            #expect_dep
            impl #impl_generics ::core::default::Default for #name #ty_generics #where_clause {
                fn default() -> Self {
                    Self::#const_name
                }
            }
        },
        (DefaultImplMode::Emit, ConstMode::Runtime, RuntimeFnPolicy::Emit) => quote! {
            #expect_dep
            impl #impl_generics ::core::default::Default for #name #ty_generics #where_clause {
                fn default() -> Self {
                    Self::#fn_name()
                }
            }
        },
        (DefaultImplMode::Emit, ConstMode::Runtime, RuntimeFnPolicy::Omit) => quote! {
            #expect_dep
            impl #impl_generics ::core::default::Default for #name #ty_generics #where_clause {
                fn default() -> Self {
                    Self {
                        #(#field_inits,)*
                    }
                }
            }
        },
        (DefaultImplMode::Omit, _, _) => TokenStream::new(),
    }
}
