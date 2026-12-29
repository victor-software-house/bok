//! Emits active grammar modules with `quote!`.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};

use super::{
    AtomChunkIr, ExtraArmIr, ExtraChunkIr, Fallibility, GrammarIr, GrammarVariantIr, ScopeArmIr,
    VariantFieldsIr,
    emit_atoms::emit_arm_body,
    emit_placeholder::{emit_placeholder_grammar, emit_reject_unmatched, emit_unknown_option_err},
    preamble::emit_module_preamble,
};
use crate::{
    error::CodegenError,
    render::tokens::{
        doc_attr, opt_cfg_attr, parse_cfg, parse_expr, parse_ident, parse_ty, str_or_pattern,
    },
    schema::grammar::GrammarModule,
};

pub(super) fn emit_grammar_module(
    module: GrammarModule,
    grammars: &[GrammarIr<'_>],
) -> Result<TokenStream, CodegenError> {
    let preamble = emit_module_preamble(module);
    let items: Vec<TokenStream> = grammars
        .iter()
        .map(emit_grammar)
        .collect::<Result<_, CodegenError>>()?;
    Ok(quote! {
        #preamble
        #(#items)*
    })
}

fn emit_grammar(g: &GrammarIr<'_>) -> Result<TokenStream, CodegenError> {
    let base_meta = parse_cfg(&g.cfg_expr, &g.def.name)?;
    let owner_meta = g
        .narrow_owner_cfg
        .as_deref()
        .map(|expr| parse_cfg(expr, &g.def.name))
        .transpose()?;
    let active_cfg = owner_meta.as_ref().map_or_else(
        || quote! { #[cfg(#base_meta)] },
        |owner| quote! { #[cfg(all(#base_meta, #owner))] },
    );

    let const_ident = parse_ident(&g.const_name, &g.def.name)?;
    let expected = &g.entries.expected_keywords;
    let active = emit_active_grammar(g, &active_cfg, &const_ident)?;
    let placeholder = owner_meta
        .as_ref()
        .map(|owner| {
            let ph_cfg = quote! { #[cfg(all(#base_meta, not(#owner)))] };
            emit_placeholder_grammar(g, &ph_cfg, &const_ident)
        })
        .transpose()?;

    Ok(quote! {
        #[cfg(#base_meta)]
        const #const_ident: &[&str] = &[#(#expected,)*];

        #active
        #placeholder
    })
}

fn emit_active_grammar(
    g: &GrammarIr<'_>,
    active_cfg: &TokenStream,
    const_ident: &Ident,
) -> Result<TokenStream, CodegenError> {
    let name_ident = parse_ident(&g.def.name, &g.def.name)?;
    let doc_token = doc_attr(&g.def.doc);

    let variants: Vec<TokenStream> = g
        .entries
        .variants
        .iter()
        .map(|var| emit_variant_def(var, &g.def.name))
        .collect::<Result<_, CodegenError>>()?;
    let inactive_variant = g
        .inactive_cfg
        .as_deref()
        .map(|expr| {
            let meta = parse_cfg(expr, &g.def.name)?;
            Ok(quote! {
                #[cfg(#meta)]
                Inactive,
            })
        })
        .transpose()?;

    let scopes_fn = (!g.entries.scopes.is_empty())
        .then(|| emit_parse_scopes(g))
        .transpose()?;
    let atom_fns: Vec<TokenStream> = g
        .atom_chunks
        .iter()
        .map(|chunk| emit_parse_atom_chunk(chunk, &g.def.name))
        .collect::<Result<_, CodegenError>>()?;
    let extra_fns: Vec<TokenStream> = g
        .extra_chunks
        .iter()
        .map(|chunk| emit_parse_extra_chunk(chunk, &g.def.name))
        .collect::<Result<_, CodegenError>>()?;
    let reject_fn = g
        .has_active_rejections()
        .then(|| emit_reject_unmatched(g, const_ident))
        .transpose()?;
    let parse_body = emit_active_parse_body(g, const_ident);

    Ok(quote! {
        #doc_token
        #active_cfg
        #[derive(Clone)]
        pub(crate) enum #name_ident {
            #(#variants,)*
            #inactive_variant
        }

        #active_cfg
        impl #name_ident {
            #scopes_fn
            #(#atom_fns)*
            #(#extra_fns)*
            #reject_fn
        }

        #active_cfg
        impl Parse for #name_ident {
            fn parse(input: ParseStream<'_>) -> Result<Self> {
                #parse_body
            }
        }
    })
}

fn emit_active_parse_body(g: &GrammarIr<'_>, const_ident: &Ident) -> TokenStream {
    let scopes_call = (!g.entries.scopes.is_empty()).then(|| {
        quote! {
            if let Some(parsed) = Self::parse_scopes(kw, span, input)? {
                return Ok(parsed);
            }
        }
    });
    let atom_calls = g.atom_chunks.iter().map(|chunk| {
        let fn_ident = format_ident!("parse_atoms_{}", chunk.index);
        let try_op = chunk.fallibility.try_op();
        quote! {
            if let Some(parsed) = Self::#fn_ident(kw, span, input)#try_op {
                return Ok(parsed);
            }
        }
    });
    let extra_calls = g.extra_chunks.iter().map(|chunk| {
        let fn_ident = format_ident!("parse_extra_{}", chunk.index);
        let try_op = chunk.fallibility.try_op();
        quote! {
            if let Some(parsed) = Self::#fn_ident(kw, span, input)#try_op {
                return Ok(parsed);
            }
        }
    });
    let fallback = if g.has_active_rejections() {
        quote! { Self::reject_unmatched(keyword, span, input) }
    } else {
        emit_unknown_option_err(&g.def.target, const_ident)
    };

    quote! {
        let ident = parse_kw(input)?;
        let span = ident.span();
        let keyword = ident.to_string();
        let kw = keyword.as_str();
        #scopes_call
        #(#atom_calls)*
        #(#extra_calls)*
        #fallback
    }
}

fn emit_variant_def(
    GrammarVariantIr {
        name,
        fields,
        cfg_expr,
    }: &GrammarVariantIr,
    owner: &str,
) -> Result<TokenStream, CodegenError> {
    let cfg_attr = opt_cfg_attr(cfg_expr.as_deref(), owner)?;
    let var_ident = parse_ident(name, owner)?;
    let field_tokens = match fields {
        VariantFieldsIr::SpanOnly => quote! { Span },
        VariantFieldsIr::Single(ty_raw) => {
            let ty = parse_ty(ty_raw, owner)?;
            quote! { #ty }
        }
        VariantFieldsIr::Boxed(ty_raw) => {
            let ty = parse_ty(ty_raw, owner)?;
            quote! { Box<#ty> }
        }
        VariantFieldsIr::Spanned(ty_raw) => {
            let ty = parse_ty(ty_raw, owner)?;
            quote! { #ty, Span }
        }
        VariantFieldsIr::BoxedSpanned(ty_raw) => {
            let ty = parse_ty(ty_raw, owner)?;
            quote! { Box<#ty>, Span }
        }
        VariantFieldsIr::ScopeList(inner_raw) => {
            let inner = parse_ty(inner_raw, owner)?;
            quote! { Vec<#inner> }
        }
        VariantFieldsIr::OptionalScopeList(inner_raw) => {
            let inner = parse_ty(inner_raw, owner)?;
            quote! { Vec<#inner>, Span }
        }
    };
    Ok(quote! {
        #cfg_attr
        #var_ident(#field_tokens)
    })
}

fn emit_parse_scopes(g: &GrammarIr<'_>) -> Result<TokenStream, CodegenError> {
    let span_ident = g.scopes_span.ident();
    let span_guard = g.scopes_span.guard_stmt();
    let arms: Vec<TokenStream> = g
        .entries
        .scopes
        .iter()
        .map(|scope| emit_scope_arm(scope, &g.def.name))
        .collect::<Result<_, CodegenError>>()?;

    Ok(quote! {
        fn parse_scopes(
            kw: &str,
            #span_ident: Span,
            input: ParseStream<'_>,
        ) -> Result<Option<Self>> {
            #span_guard
            match kw {
                #(#arms)*
                _ => Ok(None),
            }
        }
    })
}

fn emit_scope_arm(arm: &ScopeArmIr<'_>, owner: &str) -> Result<TokenStream, CodegenError> {
    let ScopeArmIr {
        scope,
        owner_cfg_expr,
    } = arm;
    let keyword = &scope.keyword;
    let var_ident = parse_ident(&scope.variant, owner)?;
    let inner_ty = parse_ty(&scope.inner, owner)?;
    let parse_call = if scope.allow_bare {
        quote! { parse_optional_scope_list::<#inner_ty>(input)? }
    } else {
        quote! { parse_scope_list::<#inner_ty>(input)? }
    };
    let constructed = if scope.allow_bare {
        quote! { Self::#var_ident(parsed, span) }
    } else {
        quote! { Self::#var_ident(parsed) }
    };

    match owner_cfg_expr {
        Some(cfg_expr) => {
            let meta = parse_cfg(cfg_expr, owner)?;
            Ok(quote! {
                #keyword => {
                    #[cfg(#meta)]
                    {
                        let parsed = #parse_call;
                        Ok(Some(#constructed))
                    }
                    #[cfg(not(#meta))]
                    {
                        #parse_call;
                        Ok(Some(Self::Inactive))
                    }
                }
            })
        }
        None => Ok(quote! {
            #keyword => {
                let parsed = #parse_call;
                Ok(Some(#constructed))
            }
        }),
    }
}

fn emit_parse_atom_chunk(chunk: &AtomChunkIr, owner: &str) -> Result<TokenStream, CodegenError> {
    let fn_ident = format_ident!("parse_atoms_{}", chunk.index);
    let ret_ty = chunk.fallibility.opt_ret_ty();
    let none_ret = chunk.fallibility.wrap_none();
    let arms: Vec<TokenStream> = chunk
        .refs
        .iter()
        .map(|aref| {
            let pat = str_or_pattern(&aref.keywords);
            let atom_ident = parse_ident(&aref.atom, owner)?;
            let var_ident = parse_ident(&aref.variant, owner)?;
            let try_op = aref.fallibility.try_op();
            let active_ret = chunk
                .fallibility
                .wrap_ok(&quote! { atom.map(Self::#var_ident) });
            match &aref.item_cfg_expr {
                Some(item_cfg) => {
                    let meta = parse_cfg(item_cfg, owner)?;
                    let skip_ident = parse_ident(&aref.skip_fn, owner)?;
                    let inactive_ret = chunk
                        .fallibility
                        .wrap_ok(&quote! { matched.then_some(Self::Inactive) });
                    Ok(quote! {
                        #pat => {
                            #[cfg(#meta)]
                            {
                                let atom = #atom_ident::try_parse(kw, span, input)#try_op;
                                #active_ret
                            }
                            #[cfg(not(#meta))]
                            {
                                let matched = atoms::#skip_ident(kw, span, input)#try_op;
                                #inactive_ret
                            }
                        }
                    })
                }
                None => Ok(quote! {
                    #pat => {
                        let atom = #atom_ident::try_parse(kw, span, input)#try_op;
                        #active_ret
                    }
                }),
            }
        })
        .collect::<Result<_, CodegenError>>()?;

    Ok(quote! {
        fn #fn_ident(
            kw: &str,
            span: Span,
            input: ParseStream<'_>,
        ) -> #ret_ty {
            match kw {
                #(#arms)*
                _ => #none_ret,
            }
        }
    })
}

fn emit_parse_extra_chunk(chunk: &ExtraChunkIr, owner: &str) -> Result<TokenStream, CodegenError> {
    let fn_ident = format_ident!("parse_extra_{}", chunk.index);
    let span_ident = chunk.active_span.ident();
    let span_guard = chunk.active_span.guard_stmt();
    let input_ident = chunk.active_input.ident();
    let ret_ty = chunk.fallibility.opt_ret_ty();
    let none_ret = chunk.fallibility.wrap_none();
    let arms: Vec<TokenStream> = chunk
        .arms
        .iter()
        .map(|arm| emit_extra_arm(arm, chunk.fallibility, owner))
        .collect::<Result<_, CodegenError>>()?;

    Ok(quote! {
        fn #fn_ident(
            kw: &str,
            #span_ident: Span,
            #input_ident: ParseStream<'_>,
        ) -> #ret_ty {
            #span_guard
            match kw {
                #(#arms)*
                _ => #none_ret,
            }
        }
    })
}

fn emit_extra_arm(
    ExtraArmIr {
        keyword,
        variant,
        lowering,
        owner_cfg_expr,
        fallibility: _,
    }: &ExtraArmIr,
    chunk_fallibility: Fallibility,
    owner: &str,
) -> Result<TokenStream, CodegenError> {
    let var_ident = parse_ident(variant, owner)?;
    let active_body = emit_arm_body(Some(&var_ident), lowering, chunk_fallibility, owner)?;
    match owner_cfg_expr {
        Some(cfg_expr) => {
            let meta = parse_cfg(cfg_expr, owner)?;
            let discard_stmt = lowering
                .discard_expr()
                .map(|raw| {
                    let expr = parse_expr(raw, owner)?;
                    Ok(quote! { #expr; })
                })
                .transpose()?;
            let inactive_ret = chunk_fallibility.wrap_some(&quote! { Self::Inactive });
            Ok(quote! {
                #keyword => {
                    #[cfg(#meta)]
                    {
                        #active_body
                    }
                    #[cfg(not(#meta))]
                    {
                        #discard_stmt
                        #inactive_ret
                    }
                }
            })
        }
        None => Ok(quote! {
            #keyword => {
                #active_body
            }
        }),
    }
}
