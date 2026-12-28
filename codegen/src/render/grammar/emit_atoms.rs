//! `quote!` token emission for
//! `crates/macros/src/syntax/attr/generated/atoms.rs`.

use proc_macro2::{Ident, TokenStream};
use quote::quote;
use syn::Meta;

use super::preamble::emit_atoms_preamble;
use super::{
    ArmLowering, AtomArmIr, AtomDefIr, AtomEnumVariantIr, AtomShapeIr, AtomSkipIr, Fallibility,
    GroupedDiscardIr,
};
use crate::error::CodegenError;
use crate::render::tokens::{
    doc_attr, parse_cfg, parse_expr, parse_ident, parse_ty, str_or_pattern,
};

pub(super) fn emit_atoms(atoms: &[AtomDefIr]) -> Result<TokenStream, CodegenError> {
    let preamble = emit_atoms_preamble();
    let items: Vec<TokenStream> = atoms
        .iter()
        .map(emit_atom)
        .collect::<Result<_, CodegenError>>()?;
    Ok(quote! {
        #preamble
        #(#items)*
    })
}

fn emit_atom(atom: &AtomDefIr) -> Result<TokenStream, CodegenError> {
    let AtomDefIr {
        name,
        doc,
        cfg_expr,
        copy,
        shape,
        input_binding,
        fallibility,
        parse_arms,
        skip,
    } = atom;

    let name_ident = parse_ident(name, "atom name")?;
    let cfg_meta = parse_cfg(cfg_expr, name)?;
    let doc_token = doc_attr(doc);
    let derive_attr = if *copy {
        quote! { #[derive(Clone, Copy)] }
    } else {
        quote! { #[derive(Clone)] }
    };
    let type_def = emit_atom_decl(&name_ident, shape, name)?;
    let input_ident = input_binding.ident();
    let ret_ty = fallibility.opt_ret_ty();
    let arms: Vec<TokenStream> = parse_arms
        .iter()
        .map(|arm| emit_atom_arm(arm, *fallibility, name))
        .collect::<Result<_, CodegenError>>()?;
    let none_ret = fallibility.wrap_none();
    let skip_fn = skip
        .as_ref()
        .map(|skip_ir| emit_atom_skip(skip_ir, atom, &cfg_meta))
        .transpose()?;

    Ok(quote! {
        #doc_token
        #[cfg(#cfg_meta)]
        #derive_attr
        #type_def

        #[cfg(#cfg_meta)]
        impl #name_ident {
            pub(crate) fn try_parse(
                kw: &str,
                span: Span,
                #input_ident: ParseStream<'_>,
            ) -> #ret_ty {
                match kw {
                    #(#arms)*
                    _ => #none_ret,
                }
            }
        }

        #skip_fn
    })
}

fn emit_atom_decl(
    name_ident: &Ident,
    shape: &AtomShapeIr,
    owner: &str,
) -> Result<TokenStream, CodegenError> {
    match shape {
        AtomShapeIr::Wrapper { inner_ty } => {
            let inner = parse_ty(inner_ty, owner)?;
            Ok(quote! {
                pub(crate) struct #name_ident(pub(crate) #inner, pub(crate) Span);
            })
        }
        AtomShapeIr::Enum { variants } => {
            let var_defs: Vec<TokenStream> = variants
                .iter()
                .map(|AtomEnumVariantIr { name, payload }| {
                    let var_ident = parse_ident(name, owner)?;
                    match payload {
                        Some(ty_raw) => {
                            let ty = parse_ty(ty_raw, owner)?;
                            Ok(quote! { #var_ident(#ty, Span) })
                        }
                        None => Ok(quote! { #var_ident(Span) }),
                    }
                })
                .collect::<Result<_, CodegenError>>()?;
            Ok(quote! {
                pub(crate) enum #name_ident {
                    #(#var_defs,)*
                }
            })
        }
    }
}

fn emit_atom_arm(
    AtomArmIr {
        keyword,
        variant,
        lowering,
    }: &AtomArmIr,
    fallibility: Fallibility,
    owner: &str,
) -> Result<TokenStream, CodegenError> {
    let var_ident = variant
        .as_deref()
        .map(|name| parse_ident(name, owner))
        .transpose()?;
    let body = emit_arm_body(var_ident.as_ref(), lowering, fallibility, owner)?;
    Ok(quote! {
        #keyword => {
            #body
        }
    })
}

fn emit_atom_skip(
    skip: &AtomSkipIr,
    atom: &AtomDefIr,
    cfg_meta: &Meta,
) -> Result<TokenStream, CodegenError> {
    let AtomSkipIr {
        fn_name,
        span_binding,
        bare_keywords,
        grouped_parse_arms,
    } = skip;
    let fn_ident = parse_ident(fn_name, &atom.name)?;
    let span_ident = span_binding.ident();
    let input_ident = atom.input_binding.ident();
    let ret_ty = atom.fallibility.bool_ret_ty();
    let body = emit_skip_body(
        bare_keywords,
        grouped_parse_arms,
        atom.fallibility,
        &atom.name,
    )?;

    Ok(quote! {
        #[cfg(all(
            any(
                feature = "with",
                feature = "getter",
                feature = "builder",
                feature = "defaults-toml",
                feature = "defaults-yaml",
                feature = "partial"
            ),
            not(#cfg_meta)
        ))]
        pub(crate) fn #fn_ident(
            kw: &str,
            #span_ident: Span,
            #input_ident: ParseStream<'_>,
        ) -> #ret_ty {
            #body
        }
    })
}

pub(super) fn emit_arm_body(
    variant: Option<&Ident>,
    lowering: &ArmLowering,
    fallibility: Fallibility,
    context: &str,
) -> Result<TokenStream, CodegenError> {
    let ctor = variant.map_or_else(|| quote! { Self }, |var_ident| quote! { Self::#var_ident });
    let (parse_stmt, constructed) = match lowering {
        ArmLowering::UnitSpan => (None, quote! { #ctor(span) }),
        ArmLowering::InlineExpr(raw) => {
            let expr = parse_expr(raw, context)?;
            (None, quote! { #ctor(#expr, span) })
        }
        ArmLowering::ParseSingle {
            expr,
            boxed,
            with_span,
        } => {
            let parsed_expr = parse_expr(expr, context)?;
            let val = if *boxed {
                quote! { Box::new(parsed) }
            } else {
                quote! { parsed }
            };
            let built = if *with_span {
                quote! { #ctor(#val, span) }
            } else {
                quote! { #ctor(#val) }
            };
            (Some(quote! { let parsed = #parsed_expr; }), built)
        }
        ArmLowering::ParseSpanned { expr, boxed } => {
            let parsed_expr = parse_expr(expr, context)?;
            let val = if *boxed {
                quote! { Box::new(parsed) }
            } else {
                quote! { parsed }
            };
            (
                Some(quote! { let (parsed, parsed_span) = #parsed_expr; }),
                quote! { #ctor(#val, parsed_span) },
            )
        }
    };
    let ret = fallibility.wrap_some(&constructed);
    Ok(quote! {
        #parse_stmt
        #ret
    })
}

pub(super) fn emit_skip_body(
    bare_keywords: &[String],
    grouped_parse_arms: &[GroupedDiscardIr],
    fallibility: Fallibility,
    context: &str,
) -> Result<TokenStream, CodegenError> {
    if grouped_parse_arms.is_empty() && fallibility == Fallibility::Infallible {
        if bare_keywords.is_empty() {
            return Ok(quote! { false });
        }
        let pat = str_or_pattern(bare_keywords);
        return Ok(quote! { matches!(kw, #pat) });
    }

    let true_ret = fallibility.wrap_bool(&quote! { true });
    let false_ret = fallibility.wrap_bool(&quote! { false });
    let bare_arm = (!bare_keywords.is_empty()).then(|| {
        let pat = str_or_pattern(bare_keywords);
        quote! { #pat => #true_ret, }
    });
    let parse_arms: Vec<TokenStream> = grouped_parse_arms
        .iter()
        .map(|GroupedDiscardIr { keywords, expr }| {
            let pat = str_or_pattern(keywords);
            let parsed_expr = parse_expr(expr, context)?;
            Ok(quote! {
                #pat => {
                    #parsed_expr;
                    #true_ret
                }
            })
        })
        .collect::<Result<_, CodegenError>>()?;

    Ok(quote! {
        match kw {
            #bare_arm
            #(#parse_arms)*
            _ => #false_ret,
        }
    })
}
