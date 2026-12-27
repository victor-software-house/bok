//! `Self` type/expression substitution and `impl Trait` guards for
//! `#[bok::builder]`.

use proc_macro2::Span;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Error, Expr, GenericArgument, GenericParam, Generics, Ident, Path, PathArguments, QSelf,
    Result, ReturnType, Token, Type, TypeParamBound, WhereClause, WherePredicate,
};

/// Rejects `impl Trait` in builder param types.
pub(super) fn reject_impl_trait(ty: &Type) -> Result<()> {
    match ty {
        Type::ImplTrait(_) => Err(Error::new(
            ty.span(),
            "`impl Trait` parameter types are not supported in `#[bok::builder]`; use a named generic type parameter instead",
        )),
        Type::Reference(node) => reject_impl_trait(&node.elem),
        Type::Slice(node) => reject_impl_trait(&node.elem),
        Type::Array(node) => reject_impl_trait(&node.elem),
        Type::Paren(node) => reject_impl_trait(&node.elem),
        Type::Group(node) => reject_impl_trait(&node.elem),
        Type::Ptr(node) => reject_impl_trait(&node.elem),
        Type::Tuple(node) => {
            for elem in &node.elems {
                reject_impl_trait(elem)?;
            }
            Ok(())
        }
        Type::Path(node) => {
            if let Some(qself) = &node.qself {
                reject_impl_trait(&qself.ty)?;
            }
            for seg in &node.path.segments {
                match &seg.arguments {
                    PathArguments::None => {}
                    PathArguments::AngleBracketed(args) => {
                        for arg in &args.args {
                            if let GenericArgument::Type(inner) = arg {
                                reject_impl_trait(inner)?;
                            }
                        }
                    }
                    PathArguments::Parenthesized(args) => {
                        for input in &args.inputs {
                            reject_impl_trait(&input.ty)?;
                        }
                        if let ReturnType::Type(_, out) = &args.output {
                            reject_impl_trait(out)?;
                        }
                    }
                }
            }
            Ok(())
        }
        Type::FnPtr(_)
        | Type::Infer(_)
        | Type::Macro(_)
        | Type::Never(_)
        | Type::TraitObject(_)
        | Type::Verbatim(_)
        | _ => Ok(()),
    }
}

/// Replaces `Self` and `Self::...` paths in a type with `replacement`.
pub(super) fn replace_self_in_ty(ty: &mut Type, replacement: &Type) {
    match ty {
        Type::Path(node) => {
            if node.qself.is_none()
                && node.path.leading_colon.is_none()
                && node
                    .path
                    .segments
                    .first()
                    .is_some_and(|seg| seg.ident == "Self")
            {
                if node.path.segments.len() == 1 {
                    *ty = replacement.clone();
                    return;
                }
                let rest: Punctuated<_, Token![::]> =
                    node.path.segments.iter().skip(1).cloned().collect();
                node.qself = Some(QSelf {
                    lt_token: Token![<](Span::call_site()),
                    ty: Box::new(replacement.clone()),
                    position: 0,
                    as_token: None,
                    gt_token: Token![>](Span::call_site()),
                });
                node.path.leading_colon = Some(Token![::](Span::call_site()));
                node.path.segments = rest;
            }
            if let Some(qself) = &mut node.qself {
                replace_self_in_ty(&mut qself.ty, replacement);
            }
            replace_self_in_path_args(&mut node.path, replacement);
        }
        Type::Reference(node) => replace_self_in_ty(&mut node.elem, replacement),
        Type::Slice(node) => replace_self_in_ty(&mut node.elem, replacement),
        Type::Array(node) => {
            replace_self_in_ty(&mut node.elem, replacement);
            replace_self_in_expr(&mut node.len, replacement);
        }
        Type::Paren(node) => replace_self_in_ty(&mut node.elem, replacement),
        Type::Group(node) => replace_self_in_ty(&mut node.elem, replacement),
        Type::Ptr(node) => replace_self_in_ty(&mut node.elem, replacement),
        Type::Tuple(node) => {
            for elem in &mut node.elems {
                replace_self_in_ty(elem, replacement);
            }
        }
        Type::FnPtr(node) => {
            for input in &mut node.inputs {
                replace_self_in_ty(&mut input.ty, replacement);
            }
            if let ReturnType::Type(_, out) = &mut node.output {
                replace_self_in_ty(out, replacement);
            }
        }
        Type::TraitObject(node) => replace_self_in_bounds(&mut node.bounds, replacement),
        Type::ImplTrait(node) => replace_self_in_bounds(&mut node.bounds, replacement),
        Type::Infer(_) | Type::Macro(_) | Type::Never(_) | Type::Verbatim(_) | _ => {}
    }
}

fn replace_self_in_expr(expr: &mut Expr, replacement: &Type) {
    match expr {
        Expr::Path(node) => {
            if node.qself.is_none()
                && node.path.leading_colon.is_none()
                && node
                    .path
                    .segments
                    .first()
                    .is_some_and(|seg| seg.ident == "Self")
                && node.path.segments.len() > 1
            {
                let rest: Punctuated<_, Token![::]> =
                    node.path.segments.iter().skip(1).cloned().collect();
                node.qself = Some(QSelf {
                    lt_token: Token![<](Span::call_site()),
                    ty: Box::new(replacement.clone()),
                    position: 0,
                    as_token: None,
                    gt_token: Token![>](Span::call_site()),
                });
                node.path.leading_colon = Some(Token![::](Span::call_site()));
                node.path.segments = rest;
            }
            if let Some(qself) = &mut node.qself {
                replace_self_in_ty(&mut qself.ty, replacement);
            }
            replace_self_in_path_args(&mut node.path, replacement);
        }
        Expr::Binary(node) => {
            replace_self_in_expr(&mut node.left, replacement);
            replace_self_in_expr(&mut node.right, replacement);
        }
        Expr::Unary(node) => replace_self_in_expr(&mut node.expr, replacement),
        Expr::Paren(node) => replace_self_in_expr(&mut node.expr, replacement),
        Expr::Group(node) => replace_self_in_expr(&mut node.expr, replacement),
        Expr::Cast(node) => {
            replace_self_in_expr(&mut node.expr, replacement);
            replace_self_in_ty(&mut node.ty, replacement);
        }
        Expr::Call(node) => {
            replace_self_in_expr(&mut node.func, replacement);
            for arg in &mut node.args {
                replace_self_in_expr(arg, replacement);
            }
        }
        Expr::Array(_)
        | Expr::Assign(_)
        | Expr::Async(_)
        | Expr::Await(_)
        | Expr::Block(_)
        | Expr::Break(_)
        | Expr::Closure(_)
        | Expr::Const(_)
        | Expr::Continue(_)
        | Expr::Field(_)
        | Expr::ForLoop(_)
        | Expr::If(_)
        | Expr::Index(_)
        | Expr::Infer(_)
        | Expr::Let(_)
        | Expr::Lit(_)
        | Expr::Loop(_)
        | Expr::Macro(_)
        | Expr::Match(_)
        | Expr::MethodCall(_)
        | Expr::Range(_)
        | Expr::RawAddr(_)
        | Expr::Reference(_)
        | Expr::Repeat(_)
        | Expr::Return(_)
        | Expr::Struct(_)
        | Expr::Try(_)
        | Expr::TryBlock(_)
        | Expr::Tuple(_)
        | Expr::Unsafe(_)
        | Expr::Verbatim(_)
        | Expr::While(_)
        | Expr::Yield(_)
        | _ => {}
    }
}

fn replace_self_in_path_args(path: &mut Path, replacement: &Type) {
    for seg in &mut path.segments {
        match &mut seg.arguments {
            PathArguments::None => {}
            PathArguments::AngleBracketed(args) => {
                for arg in &mut args.args {
                    match arg {
                        GenericArgument::Type(inner) => replace_self_in_ty(inner, replacement),
                        GenericArgument::AssocType(assoc) => {
                            replace_self_in_ty(&mut assoc.ty, replacement);
                        }
                        GenericArgument::Constraint(constraint) => {
                            replace_self_in_bounds(&mut constraint.bounds, replacement);
                        }
                        GenericArgument::AssocConst(assoc) => {
                            replace_self_in_expr(&mut assoc.value, replacement);
                        }
                        GenericArgument::Const(expr) => {
                            replace_self_in_expr(expr, replacement);
                        }
                        GenericArgument::Lifetime(_) | _ => {}
                    }
                }
            }
            PathArguments::Parenthesized(args) => {
                for input in &mut args.inputs {
                    replace_self_in_ty(&mut input.ty, replacement);
                }
                if let ReturnType::Type(_, out) = &mut args.output {
                    replace_self_in_ty(out, replacement);
                }
            }
        }
    }
}

fn replace_self_in_bounds(bounds: &mut Punctuated<TypeParamBound, Token![+]>, replacement: &Type) {
    for bound in bounds {
        if let TypeParamBound::Trait(trait_bound) = bound {
            replace_self_in_path_args(&mut trait_bound.path, replacement);
        }
    }
}

/// Replaces `Self` in generic type bounds, const param types, and `where`
/// predicates.
pub(super) fn replace_self_in_generics(generics: &mut Generics, replacement: &Type) {
    for param in &mut generics.params {
        match param {
            GenericParam::Type(ty_param) => {
                replace_self_in_bounds(&mut ty_param.bounds, replacement);
            }
            GenericParam::Const(const_param) => {
                replace_self_in_ty(&mut const_param.ty, replacement);
            }
            GenericParam::Lifetime(_) => {}
        }
    }
    if let Some(where_clause) = &mut generics.where_clause {
        replace_self_in_where(where_clause, replacement);
    }
}

fn replace_self_in_where(where_clause: &mut WhereClause, replacement: &Type) {
    for pred in &mut where_clause.predicates {
        if let WherePredicate::Type(pred_ty) = pred {
            replace_self_in_ty(&mut pred_ty.bounded_ty, replacement);
            replace_self_in_bounds(&mut pred_ty.bounds, replacement);
        }
    }
}

/// Extracts the last path ident from an `impl` target (for example, `Client`).
pub(super) fn self_type_ident(self_ty: &Type) -> Option<&Ident> {
    match self_ty {
        Type::Path(node) if node.qself.is_none() => node.path.segments.last().map(|seg| &seg.ident),
        Type::Group(node) => self_type_ident(&node.elem),
        Type::Paren(node) => self_type_ident(&node.elem),
        Type::Array(_)
        | Type::FnPtr(_)
        | Type::ImplTrait(_)
        | Type::Infer(_)
        | Type::Macro(_)
        | Type::Never(_)
        | Type::Path(_)
        | Type::Ptr(_)
        | Type::Reference(_)
        | Type::Slice(_)
        | Type::TraitObject(_)
        | Type::Tuple(_)
        | Type::Verbatim(_)
        | _ => None,
    }
}
