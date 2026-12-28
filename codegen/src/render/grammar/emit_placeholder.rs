//! Emits stub grammars and reject arms with `quote!`.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};
use syn::Meta;

use super::emit_atoms::emit_skip_body;
use super::{
    AtomChunkIr, AtomRefIr, ExtraChunkIr, Fallibility, GrammarIr, InputBinding, UnscopedRejectIr,
};
use crate::error::CodegenError;
use crate::render::tokens::{doc_attr, parse_cfg, parse_ident, raw_str_lit, str_or_pattern};

pub(super) fn emit_placeholder_grammar(
    g: &GrammarIr,
    ph_cfg: &TokenStream,
    const_ident: &Ident,
) -> Result<TokenStream, CodegenError> {
    let name_ident = parse_ident(&g.name, &g.name)?;
    let doc_1 = doc_attr(&format!(
        "Syntax-validating placeholder for `{}` when its owning feature is",
        g.name
    ));
    let doc_2 = doc_attr("disabled.");

    let skip_atom_fns: Vec<TokenStream> = g
        .atom_chunks
        .iter()
        .map(|chunk| emit_skip_atom_chunk(chunk, &g.name))
        .collect::<Result<_, CodegenError>>()?;
    let skip_extra_fns: Vec<TokenStream> = g
        .extra_chunks
        .iter()
        .map(|chunk| emit_skip_extra_chunk(chunk, &g.name))
        .collect::<Result<_, CodegenError>>()?;

    let skip_atom_calls = g.atom_chunks.iter().map(|chunk| {
        let fn_ident = format_ident!("skip_atoms_{}", chunk.index);
        let try_op = chunk.fallibility.try_op();
        quote! {
            if Self::#fn_ident(kw, span, input)#try_op {
                return Ok(Self);
            }
        }
    });
    let skip_extra_calls = g.extra_chunks.iter().map(|chunk| {
        let fn_ident = format_ident!("skip_extra_{}", chunk.index);
        let try_op = chunk.fallibility.try_op();
        quote! {
            if Self::#fn_ident(kw, span, input)#try_op {
                return Ok(Self);
            }
        }
    });
    let fallback = emit_placeholder_fallback(g, const_ident);

    Ok(quote! {
        #doc_1
        #doc_2
        #ph_cfg
        pub(crate) struct #name_ident;

        #ph_cfg
        impl #name_ident {
            #(#skip_atom_fns)*
            #(#skip_extra_fns)*
        }

        #ph_cfg
        impl Parse for #name_ident {
            fn parse(input: ParseStream<'_>) -> Result<Self> {
                let ident = parse_kw(input)?;
                let span = ident.span();
                let keyword = ident.to_string();
                let kw = keyword.as_str();
                #(#skip_atom_calls)*
                #(#skip_extra_calls)*
                #fallback
            }
        }
    })
}

fn emit_placeholder_fallback(g: &GrammarIr, const_ident: &Ident) -> TokenStream {
    let unknown_err = emit_unknown_option_err(&g.target_lit, const_ident);
    if !g.has_placeholder_rejections() {
        return unknown_err;
    }

    let ambiguous_arm = g.reject_ambiguous_builder_affix.then(|| {
        quote! {
            "prefix" | "no_prefix" => {
                Err(MacroError::AmbiguousBuilderAffix { key: keyword, span }.into())
            }
        }
    });
    let nested_arm = (!g.reject_nested_scopes.is_empty()).then(|| {
        let pat = str_or_pattern(&g.reject_nested_scopes);
        quote! {
            #pat if input.peek(Paren) => {
                Err(MacroError::NestedScope { scope: keyword, span }.into())
            }
        }
    });
    quote! {
        match kw {
            #ambiguous_arm
            #nested_arm
            _ => #unknown_err,
        }
    }
}

fn emit_skip_atom_chunk(chunk: &AtomChunkIr, owner: &str) -> Result<TokenStream, CodegenError> {
    let fn_ident = format_ident!("skip_atoms_{}", chunk.index);
    let ret_ty = chunk.fallibility.bool_ret_ty();
    let false_ret = chunk.fallibility.wrap_bool(&quote! { false });
    let arms: Vec<TokenStream> = chunk
        .refs
        .iter()
        .map(|aref| emit_skip_atom_arm(aref, chunk.fallibility, owner))
        .collect::<Result<_, CodegenError>>()?;

    Ok(quote! {
        fn #fn_ident(
            kw: &str,
            span: Span,
            input: ParseStream<'_>,
        ) -> #ret_ty {
            match kw {
                #(#arms)*
                _ => #false_ret,
            }
        }
    })
}

fn emit_skip_atom_arm(
    aref: &AtomRefIr,
    chunk_fallibility: Fallibility,
    owner: &str,
) -> Result<TokenStream, CodegenError> {
    let pat = str_or_pattern(&aref.keywords);
    let atom_ident = parse_ident(&aref.atom, owner)?;
    let try_op = aref.fallibility.try_op();
    let parse_check = chunk_fallibility
        .wrap_ok(&quote! { #atom_ident::try_parse(kw, span, input)#try_op.is_some() });

    if aref.always_active {
        return Ok(quote! {
            #pat => #parse_check,
        });
    }

    let atom_cfg: Meta = parse_cfg(&aref.atom_cfg_expr, owner)?;
    let skip_ident = parse_ident(&aref.skip_fn, owner)?;
    let skip_check =
        chunk_fallibility.wrap_ok(&quote! { atoms::#skip_ident(kw, span, input)#try_op });

    Ok(quote! {
        #pat => {
            #[cfg(#atom_cfg)]
            {
                #parse_check
            }
            #[cfg(not(#atom_cfg))]
            {
                #skip_check
            }
        }
    })
}

fn emit_skip_extra_chunk(chunk: &ExtraChunkIr, owner: &str) -> Result<TokenStream, CodegenError> {
    let fn_ident = format_ident!("skip_extra_{}", chunk.index);
    let span_ident = chunk.placeholder_span.ident();
    let input_ident = chunk.placeholder_input.ident();
    let ret_ty = chunk.fallibility.bool_ret_ty();
    let body = emit_skip_body(
        &chunk.placeholder_bare_keywords,
        &chunk.placeholder_grouped_arms,
        chunk.fallibility,
        owner,
    )?;

    Ok(quote! {
        fn #fn_ident(
            kw: &str,
            #span_ident: Span,
            #input_ident: ParseStream<'_>,
        ) -> #ret_ty {
            #body
        }
    })
}

pub(super) fn emit_reject_unmatched(
    g: &GrammarIr,
    const_ident: &Ident,
) -> Result<TokenStream, CodegenError> {
    let input_binding = if g.reject_nested_scopes.is_empty() {
        InputBinding::Unused
    } else {
        InputBinding::Used
    };
    let input_ident = input_binding.ident();
    let unscoped_arms: Vec<TokenStream> = g
        .reject_unscoped
        .iter()
        .map(|UnscopedRejectIr { keywords, help }| {
            let pat = str_or_pattern(keywords);
            let help_lit = raw_str_lit(help, &g.name)?;
            Ok(quote! {
                #pat => Err(MacroError::UnscopedOption {
                    key: keyword,
                    help: #help_lit,
                    span,
                }
                .into()),
            })
        })
        .collect::<Result<_, CodegenError>>()?;
    let ambiguous_arm = g.reject_ambiguous_builder_affix.then(|| {
        quote! {
            "prefix" | "no_prefix" => {
                Err(MacroError::AmbiguousBuilderAffix { key: keyword, span }.into())
            }
        }
    });
    let struct_only_arm = (!g.reject_struct_only.is_empty()).then(|| {
        let pat = str_or_pattern(&g.reject_struct_only);
        quote! {
            #pat => Err(MacroError::InvalidUsage {
                message: format!(
                    "`{keyword}` only applies to `#[derive(bok::Builder)]` on structs"
                ),
                help: None,
                span,
            }
            .into()),
        }
    });
    let nested_scope_arm = (!g.reject_nested_scopes.is_empty()).then(|| {
        let pat = str_or_pattern(&g.reject_nested_scopes);
        quote! {
            #pat if input.peek(Paren) => {
                Err(MacroError::NestedScope { scope: keyword, span }.into())
            }
        }
    });
    let unknown_err = emit_unknown_option_err(&g.target_lit, const_ident);

    Ok(quote! {
        fn reject_unmatched(
            keyword: String,
            span: Span,
            #input_ident: ParseStream<'_>,
        ) -> Result<Self> {
            match keyword.as_str() {
                #(#unscoped_arms)*
                #ambiguous_arm
                #struct_only_arm
                #nested_scope_arm
                _ => #unknown_err,
            }
        }
    })
}

pub(super) fn emit_unknown_option_err(target: &str, const_ident: &Ident) -> TokenStream {
    quote! {
        Err(MacroError::UnknownOption {
            option: keyword,
            target: #target,
            expected: #const_ident,
            span,
        }
        .into())
    }
}
