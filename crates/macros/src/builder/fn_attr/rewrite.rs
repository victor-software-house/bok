//! Rewrites `Self` and `impl Trait` args.

use std::collections::BTreeSet;

use proc_macro2::Span;
use quote::format_ident;
use syn::punctuated::Punctuated;
use syn::{
    Expr, GenericArgument, GenericParam, Generics, Ident, Path, PathArguments, QSelf, ReturnType,
    Token, Type, TypeParam, TypeParamBound, TypePath, WhereClause, WherePredicate,
};

/// Rewrites every `impl Trait` inside `ty` into synthetic generic type params.
pub(super) struct ImplTraitDesugarer {
    next_index: usize,
    used_names: BTreeSet<String>,
    pub(super) synthetic: Vec<TypeParam>,
}

impl ImplTraitDesugarer {
    pub(super) fn new(existing: &[&Generics]) -> Self {
        let mut used_names = BTreeSet::new();
        for generics in existing {
            for param in &generics.params {
                match param {
                    GenericParam::Type(tp) => {
                        used_names.insert(tp.ident.to_string());
                    }
                    GenericParam::Const(cp) => {
                        used_names.insert(cp.ident.to_string());
                    }
                    GenericParam::Lifetime(_) => {}
                }
            }
        }
        Self {
            next_index: 0,
            used_names,
            synthetic: Vec::new(),
        }
    }

    pub(super) fn desugar_ty(&mut self, ty: &mut Type) {
        match ty {
            Type::ImplTrait(impl_trait) => {
                for bound in &mut impl_trait.bounds {
                    if let TypeParamBound::Trait(trait_bound) = bound {
                        self.desugar_path_args(&mut trait_bound.path);
                    }
                }
                let ident = self.fresh_ident(impl_trait.impl_token.span);
                let bounds = impl_trait.bounds.clone();
                self.synthetic.push(TypeParam {
                    attrs: Vec::new(),
                    ident: ident.clone(),
                    colon_token: Some(Token![:](impl_trait.impl_token.span)),
                    bounds,
                    default: None,
                });
                *ty = Type::Path(TypePath {
                    qself: None,
                    path: Path::from(ident),
                    attrs: Vec::new(),
                });
            }
            Type::Reference(node) => self.desugar_ty(&mut node.elem),
            Type::Slice(node) => self.desugar_ty(&mut node.elem),
            Type::Array(node) => self.desugar_ty(&mut node.elem),
            Type::Paren(node) => self.desugar_ty(&mut node.elem),
            Type::Group(node) => self.desugar_ty(&mut node.elem),
            Type::Ptr(node) => self.desugar_ty(&mut node.elem),
            Type::Tuple(node) => {
                for elem in &mut node.elems {
                    self.desugar_ty(elem);
                }
            }
            Type::Path(node) => {
                if let Some(qself) = &mut node.qself {
                    self.desugar_ty(&mut qself.ty);
                }
                self.desugar_path_args(&mut node.path);
            }
            Type::FnPtr(_)
            | Type::Infer(_)
            | Type::Macro(_)
            | Type::Never(_)
            | Type::TraitObject(_)
            | Type::Verbatim(_)
            | _ => {}
        }
    }

    /// Inserts synthetic type params after lifetimes and existing type params
    /// (and before any const params).
    pub(super) fn insert_into(&self, generics: &mut Generics) {
        if self.synthetic.is_empty() {
            return;
        }
        let existing: Vec<GenericParam> = generics.params.iter().cloned().collect();
        let mut rebuilt = Punctuated::new();
        rebuilt.extend(
            existing
                .iter()
                .filter(|p| matches!(p, GenericParam::Lifetime(_)))
                .cloned(),
        );
        rebuilt.extend(
            existing
                .iter()
                .filter(|p| matches!(p, GenericParam::Type(_)))
                .cloned(),
        );
        rebuilt.extend(self.synthetic.iter().cloned().map(GenericParam::Type));
        rebuilt.extend(
            existing
                .into_iter()
                .filter(|p| matches!(p, GenericParam::Const(_))),
        );
        generics.params = rebuilt;
    }

    fn desugar_path_args(&mut self, path: &mut Path) {
        for seg in &mut path.segments {
            match &mut seg.arguments {
                PathArguments::None => {}
                PathArguments::AngleBracketed(args) => {
                    for arg in &mut args.args {
                        match arg {
                            GenericArgument::Type(inner) => self.desugar_ty(inner),
                            GenericArgument::AssocType(assoc) => self.desugar_ty(&mut assoc.ty),
                            GenericArgument::Lifetime(_)
                            | GenericArgument::Const(_)
                            | GenericArgument::AssocConst(_)
                            | GenericArgument::Constraint(_)
                            | _ => {}
                        }
                    }
                }
                PathArguments::Parenthesized(args) => {
                    for input in &mut args.inputs {
                        self.desugar_ty(&mut input.ty);
                    }
                    if let ReturnType::Type(_, out) = &mut args.output {
                        self.desugar_ty(out);
                    }
                }
            }
        }
    }

    fn fresh_ident(&mut self, span: Span) -> Ident {
        loop {
            let name = format!("__BokImpl{}", self.next_index);
            self.next_index += 1;
            if self.used_names.insert(name.clone()) {
                return format_ident!("{name}", span = span);
            }
        }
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
