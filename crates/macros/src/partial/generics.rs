//! Checks used generic args on `Partial`.

use std::collections::BTreeSet;

use proc_macro2::{TokenStream, TokenTree};
use syn::{
    GenericArgument, GenericParam, Generics, PathArguments, Result, ReturnType, Type,
    TypeParamBound,
};

use super::parse::{PartialFieldShape, PartialFieldSpec};
use crate::error::MacroError;

/// Rejects type or lifetime args not used by any `Partial` field.
pub(super) fn check_used_generics(generics: &Generics, specs: &[PartialFieldSpec]) -> Result<()> {
    let mut used_idents = BTreeSet::new();
    let mut used_lifetimes = BTreeSet::new();
    for spec in specs {
        let ty = match &spec.shape {
            PartialFieldShape::Plain(ty)
            | PartialFieldShape::FlattenedOption(ty)
            | PartialFieldShape::WrappedOption(ty)
            | PartialFieldShape::Nested(ty) => ty,
        };
        collect_from_ty(ty, &mut used_idents, &mut used_lifetimes);
    }

    for param in &generics.params {
        match param {
            GenericParam::Type(tp) if !used_idents.contains(&tp.ident.to_string()) => {
                return Err(MacroError::InvalidUsage {
                    message: format!(
                        "generic type parameter `{}` is not used by any non-skipped `Partial` field",
                        tp.ident
                    ),
                    help: Some(
                        "remove `skip` on a field using this parameter or include it in `nested = CustomPartial<...>`",
                    ),
                    span: tp.ident.span(),
                }
                .into());
            }
            GenericParam::Lifetime(lp)
                if !used_lifetimes.contains(&lp.lifetime.ident.to_string()) =>
            {
                return Err(MacroError::InvalidUsage {
                    message: format!(
                        "lifetime parameter `{}` is not used by any non-skipped `Partial` field",
                        lp.lifetime
                    ),
                    help: Some(
                        "remove `skip` on a field using this lifetime or include it in `nested = CustomPartial<...>`",
                    ),
                    span: lp.lifetime.span(),
                }
                .into());
            }
            GenericParam::Type(_) | GenericParam::Lifetime(_) | GenericParam::Const(_) => {}
        }
    }
    Ok(())
}

fn collect_from_ty(ty: &Type, idents: &mut BTreeSet<String>, lifetimes: &mut BTreeSet<String>) {
    match ty {
        Type::Path(tp) => {
            if let Some(qself) = &tp.qself {
                collect_from_ty(&qself.ty, idents, lifetimes);
            } else if tp.path.leading_colon.is_none()
                && let Some(first) = tp.path.segments.first()
            {
                idents.insert(first.ident.to_string());
            }
            for seg in &tp.path.segments {
                collect_from_args(&seg.arguments, idents, lifetimes);
            }
        }
        Type::Reference(r) => {
            if let Some(lt) = &r.lifetime {
                lifetimes.insert(lt.ident.to_string());
            }
            collect_from_ty(&r.elem, idents, lifetimes);
        }
        Type::Slice(s) => collect_from_ty(&s.elem, idents, lifetimes),
        Type::Array(a) => collect_from_ty(&a.elem, idents, lifetimes),
        Type::Ptr(p) => collect_from_ty(&p.elem, idents, lifetimes),
        Type::Paren(p) => collect_from_ty(&p.elem, idents, lifetimes),
        Type::Group(g) => collect_from_ty(&g.elem, idents, lifetimes),
        Type::Tuple(t) => {
            for elem in &t.elems {
                collect_from_ty(elem, idents, lifetimes);
            }
        }
        Type::FnPtr(f) => {
            for input in &f.inputs {
                collect_from_ty(&input.ty, idents, lifetimes);
            }
            if let ReturnType::Type(_, out) = &f.output {
                collect_from_ty(out, idents, lifetimes);
            }
        }
        Type::ImplTrait(it) => collect_from_bounds(&it.bounds, idents, lifetimes),
        Type::TraitObject(to) => collect_from_bounds(&to.bounds, idents, lifetimes),
        Type::Macro(m) => collect_from_tokens(m.mac.tokens.clone(), idents, lifetimes),
        Type::Infer(_) | Type::Never(_) | Type::Verbatim(_) | _ => {}
    }
}

fn collect_from_args(
    args: &PathArguments,
    idents: &mut BTreeSet<String>,
    lifetimes: &mut BTreeSet<String>,
) {
    match args {
        PathArguments::None => {}
        PathArguments::AngleBracketed(angle) => {
            for arg in &angle.args {
                match arg {
                    GenericArgument::Type(inner) => collect_from_ty(inner, idents, lifetimes),
                    GenericArgument::Lifetime(lt) => {
                        lifetimes.insert(lt.ident.to_string());
                    }
                    GenericArgument::AssocType(assoc) => {
                        if let Some(g) = &assoc.generics {
                            for inner in &g.args {
                                match inner {
                                    GenericArgument::Type(t) => {
                                        collect_from_ty(t, idents, lifetimes);
                                    }
                                    GenericArgument::Lifetime(lt) => {
                                        lifetimes.insert(lt.ident.to_string());
                                    }
                                    GenericArgument::Const(_)
                                    | GenericArgument::AssocType(_)
                                    | GenericArgument::AssocConst(_)
                                    | GenericArgument::Constraint(_)
                                    | _ => {}
                                }
                            }
                        }
                        collect_from_ty(&assoc.ty, idents, lifetimes);
                    }
                    GenericArgument::Constraint(c) => {
                        collect_from_bounds(&c.bounds, idents, lifetimes);
                    }
                    GenericArgument::Const(_) | GenericArgument::AssocConst(_) | _ => {}
                }
            }
        }
        PathArguments::Parenthesized(paren) => {
            for input in &paren.inputs {
                collect_from_ty(&input.ty, idents, lifetimes);
            }
            if let ReturnType::Type(_, out) = &paren.output {
                collect_from_ty(out, idents, lifetimes);
            }
        }
    }
}

fn collect_from_bounds<'a>(
    bounds: impl IntoIterator<Item = &'a TypeParamBound>,
    idents: &mut BTreeSet<String>,
    lifetimes: &mut BTreeSet<String>,
) {
    for bound in bounds {
        match bound {
            TypeParamBound::Lifetime(lt) => {
                lifetimes.insert(lt.ident.to_string());
            }
            TypeParamBound::Trait(tr) => {
                for seg in &tr.path.segments {
                    collect_from_args(&seg.arguments, idents, lifetimes);
                }
            }
            TypeParamBound::PreciseCapture(_) | TypeParamBound::Verbatim(_) | _ => {}
        }
    }
}

fn collect_from_tokens(
    stream: TokenStream,
    idents: &mut BTreeSet<String>,
    lifetimes: &mut BTreeSet<String>,
) {
    let mut iter = stream.into_iter();
    while let Some(tree) = iter.next() {
        match tree {
            TokenTree::Ident(id) => {
                idents.insert(id.to_string());
            }
            TokenTree::Punct(p) if p.as_char() == '\'' => {
                if let Some(TokenTree::Ident(lt)) = iter.next() {
                    lifetimes.insert(lt.to_string());
                }
            }
            TokenTree::Group(g) => collect_from_tokens(g.stream(), idents, lifetimes),
            TokenTree::Punct(_) | TokenTree::Literal(_) => {}
        }
    }
}
