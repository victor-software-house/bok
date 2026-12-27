//! `Default` and inherent defaults constructor rendering for
//! `#[derive(Defaults)]`.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{Attribute, DeriveInput, Ident, Visibility};

use super::emit::ConstMode;
use super::{DefaultImplPolicy, DefaultsStructOptions};
use crate::attr::deprecated_attrs;
use crate::defaults::MacroDefaults;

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
    default_policy: DefaultImplPolicy,
    const_name: Ident,
    fn_name: Ident,
    field_inits: &'a [TokenStream],
}

pub(super) fn emit_impls(
    parsed: &DeriveInput,
    struct_opts: &DefaultsStructOptions,
    file_rel: &str,
    mode: ConstMode,
    field_inits: &[TokenStream],
) -> TokenStream {
    let vis = struct_opts.vis.as_ref().map_or(&parsed.vis, |(vis, _)| vis);
    let deprecated = deprecated_attrs(&parsed.attrs);
    let naming = &MacroDefaults::get().naming;
    let const_name = struct_opts.const_name.as_ref().map_or_else(
        || Ident::new(&naming.defaults_const, Span::call_site()),
        |(id, _)| id.clone(),
    );
    let fn_name = struct_opts.fn_name.as_ref().map_or_else(
        || Ident::new(&naming.defaults_fn, Span::call_site()),
        |(id, _)| id.clone(),
    );
    let default_policy = struct_opts
        .default_impl
        .map_or(DefaultImplPolicy::Emit, |(policy, _)| policy);
    let runtime_fn = if default_policy == DefaultImplPolicy::Skip
        || struct_opts.fn_name.is_some()
        || struct_opts.scoped_vis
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
        mode,
        runtime_fn,
        default_policy,
        const_name,
        fn_name,
        field_inits,
    };

    let dep_track = emit_dep_track(file_rel);
    let ctor_block = emit_ctor_block(&ctx);
    let default_impl = emit_default_impl(&ctx);

    quote! {
        const _: () = {
            #dep_track
        };
        #ctor_block
        #default_impl
    }
}

/// Emits a zero-runtime-cost `include_bytes!` rebuild hook until
/// `proc_macro::tracked::path` (rust-lang/rust#99515) stabilizes.
fn emit_dep_track(file_rel: &str) -> TokenStream {
    quote! {
        const _: &[u8] = ::core::include_bytes!(
            // ast-grep-ignore: concat-macro
            ::core::concat!(::core::env!("CARGO_MANIFEST_DIR"), "/", #file_rel)
        );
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
    // Only unconditional `#[deprecated]` is collected and the impl names
    // `#name`.
    let expect_dep = (!deprecated.is_empty())
        .then(|| quote! { #[expect(deprecated, reason = "generated impl for deprecated target")] });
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
    // Only unconditional `#[deprecated]` is collected and the impl names
    // `#name`.
    let expect_dep = (!ctx.deprecated.is_empty())
        .then(|| quote! { #[expect(deprecated, reason = "generated impl for deprecated target")] });
    let const_name = &ctx.const_name;
    let fn_name = &ctx.fn_name;
    let field_inits = ctx.field_inits;
    let (impl_generics, ty_generics, where_clause) = ctx.parsed.generics.split_for_impl();
    match (ctx.default_policy, ctx.mode, ctx.runtime_fn) {
        (DefaultImplPolicy::Emit, ConstMode::Const, _) => quote! {
            #expect_dep
            impl #impl_generics ::core::default::Default for #name #ty_generics #where_clause {
                fn default() -> Self {
                    Self::#const_name
                }
            }
        },
        (DefaultImplPolicy::Emit, ConstMode::Runtime, RuntimeFnPolicy::Emit) => quote! {
            #expect_dep
            impl #impl_generics ::core::default::Default for #name #ty_generics #where_clause {
                fn default() -> Self {
                    Self::#fn_name()
                }
            }
        },
        (DefaultImplPolicy::Emit, ConstMode::Runtime, RuntimeFnPolicy::Omit) => quote! {
            #expect_dep
            impl #impl_generics ::core::default::Default for #name #ty_generics #where_clause {
                fn default() -> Self {
                    Self {
                        #(#field_inits,)*
                    }
                }
            }
        },
        (DefaultImplPolicy::Skip, _, _) => TokenStream::new(),
    }
}
