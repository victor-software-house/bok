//! Type and lifetime rewrites for `#[bok::builder]`.

use proc_macro2::Span;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Error, GenericArgument, GenericParam, Generics, Ident, Lifetime, LifetimeParam, Path,
    PathArguments, QSelf, Result, ReturnType, Token, Type, TypeParamBound, WhereClause,
    WherePredicate,
};

/// Rejects `impl Trait` in builder param types.
pub(crate) fn reject_impl_trait(ty: &Type) -> Result<()> {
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
pub(crate) fn replace_self_in_ty(ty: &mut Type, replacement: &Type) {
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
        Type::Array(node) => replace_self_in_ty(&mut node.elem, replacement),
        Type::Paren(node) => replace_self_in_ty(&mut node.elem, replacement),
        Type::Group(node) => replace_self_in_ty(&mut node.elem, replacement),
        Type::Ptr(node) => replace_self_in_ty(&mut node.elem, replacement),
        Type::Tuple(node) => {
            for elem in &mut node.elems {
                replace_self_in_ty(elem, replacement);
            }
        }
        Type::FnPtr(_)
        | Type::ImplTrait(_)
        | Type::Infer(_)
        | Type::Macro(_)
        | Type::Never(_)
        | Type::TraitObject(_)
        | Type::Verbatim(_)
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

/// Replaces `Self` in generic type bounds and `where` predicates.
pub(crate) fn replace_self_in_generics(generics: &mut Generics, replacement: &Type) {
    for param in &mut generics.params {
        if let GenericParam::Type(ty_param) = param {
            replace_self_in_bounds(&mut ty_param.bounds, replacement);
        }
    }
    if let Some(where_clause) = &mut generics.where_clause {
        replace_self_in_where(where_clause, replacement);
    }
}

/// Replaces `Self` in a `where` clause (bounded types and trait bounds).
pub(crate) fn replace_self_in_where(where_clause: &mut WhereClause, replacement: &Type) {
    for pred in &mut where_clause.predicates {
        if let WherePredicate::Type(pred_ty) = pred {
            replace_self_in_ty(&mut pred_ty.bounded_ty, replacement);
            replace_self_in_bounds(&mut pred_ty.bounds, replacement);
        }
    }
}

/// Extracts the last path ident from an `impl` target (for example, `Client`).
pub(crate) fn self_type_ident(self_ty: &Type) -> Option<&Ident> {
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

/// Replaces elided input refs with fresh lifetimes and binds elided outputs.
pub(crate) struct LifetimeElider {
    next_index: usize,
    pub(crate) synthetic: Vec<Lifetime>,
    pub(crate) input_lifetimes: Vec<Lifetime>,
}

impl LifetimeElider {
    pub(crate) fn new() -> Self {
        Self {
            next_index: 0,
            synthetic: Vec::new(),
            input_lifetimes: Vec::new(),
        }
    }

    pub(crate) fn fresh_named(&mut self, name: &str, span: Span) -> Lifetime {
        let lt = Lifetime::new(name, span);
        self.synthetic.push(lt.clone());
        self.record_input(&lt);
        lt
    }

    fn fresh_arg(&mut self, span: Span) -> Lifetime {
        let index = self.next_index;
        self.next_index += 1;
        let lt = Lifetime::new(&format!("'__bok_{index}"), span);
        self.synthetic.push(lt.clone());
        self.record_input(&lt);
        lt
    }

    pub(crate) fn record_input(&mut self, lt: &Lifetime) {
        if lt.ident != "static" && !self.input_lifetimes.iter().any(|seen| seen == lt) {
            self.input_lifetimes.push(lt.clone());
        }
    }

    /// Replaces elided lifetimes in one input param with fresh names.
    pub(crate) fn elide_input_ty(&mut self, ty: &mut Type) {
        match ty {
            Type::Reference(node) => {
                match &node.lifetime {
                    None => node.lifetime = Some(self.fresh_arg(node.and_token.span)),
                    Some(lt) if lt.ident == "_" => {
                        node.lifetime = Some(self.fresh_arg(lt.span()));
                    }
                    Some(lt) => self.record_input(lt),
                }
                self.elide_input_ty(&mut node.elem);
            }
            Type::Slice(node) => self.elide_input_ty(&mut node.elem),
            Type::Array(node) => self.elide_input_ty(&mut node.elem),
            Type::Paren(node) => self.elide_input_ty(&mut node.elem),
            Type::Group(node) => self.elide_input_ty(&mut node.elem),
            Type::Ptr(node) => self.elide_input_ty(&mut node.elem),
            Type::Tuple(node) => {
                for elem in &mut node.elems {
                    self.elide_input_ty(elem);
                }
            }
            Type::Path(node) => {
                if let Some(qself) = &mut node.qself {
                    self.elide_input_ty(&mut qself.ty);
                }
                for seg in &mut node.path.segments {
                    if let PathArguments::AngleBracketed(args) = &mut seg.arguments {
                        for arg in &mut args.args {
                            match arg {
                                GenericArgument::Lifetime(lt) if lt.ident == "_" => {
                                    *lt = self.fresh_arg(lt.span());
                                }
                                GenericArgument::Lifetime(lt) => self.record_input(lt),
                                GenericArgument::Type(inner) => self.elide_input_ty(inner),
                                GenericArgument::Const(_)
                                | GenericArgument::AssocType(_)
                                | GenericArgument::AssocConst(_)
                                | GenericArgument::Constraint(_)
                                | _ => {}
                            }
                        }
                    }
                }
            }
            Type::FnPtr(_)
            | Type::ImplTrait(_)
            | Type::Infer(_)
            | Type::Macro(_)
            | Type::Never(_)
            | Type::TraitObject(_)
            | Type::Verbatim(_)
            | _ => {}
        }
    }

    /// Binds elided lifetimes in the return signature per Rust elision rules.
    pub(crate) fn bind_return_ty(&self, ret: &mut ReturnType, receiver_lt: Option<&Lifetime>) {
        let target_lt = receiver_lt.or_else(|| {
            (self.input_lifetimes.len() == 1)
                .then(|| self.input_lifetimes.first())
                .flatten()
        });
        let Some(target_lt) = target_lt else {
            return;
        };
        if let ReturnType::Type(_, ty) = ret {
            fill_elided_output_ty(ty, target_lt);
        }
    }

    /// Prepends all synthetic lifetimes onto `generics`.
    pub(crate) fn prepend_synthetic(&self, generics: &mut Generics) {
        for lt in self.synthetic.iter().rev() {
            generics
                .params
                .insert(0, GenericParam::Lifetime(LifetimeParam::new(lt.clone())));
        }
    }
}

fn fill_elided_output_ty(ty: &mut Type, target: &Lifetime) {
    match ty {
        Type::Reference(node) => {
            if node.lifetime.as_ref().is_none_or(|lt| lt.ident == "_") {
                node.lifetime = Some(target.clone());
            }
            fill_elided_output_ty(&mut node.elem, target);
        }
        Type::Slice(node) => fill_elided_output_ty(&mut node.elem, target),
        Type::Array(node) => fill_elided_output_ty(&mut node.elem, target),
        Type::Paren(node) => fill_elided_output_ty(&mut node.elem, target),
        Type::Group(node) => fill_elided_output_ty(&mut node.elem, target),
        Type::Ptr(node) => fill_elided_output_ty(&mut node.elem, target),
        Type::Tuple(node) => {
            for elem in &mut node.elems {
                fill_elided_output_ty(elem, target);
            }
        }
        Type::Path(node) => {
            if let Some(qself) = &mut node.qself {
                fill_elided_output_ty(&mut qself.ty, target);
            }
            for seg in &mut node.path.segments {
                if let PathArguments::AngleBracketed(args) = &mut seg.arguments {
                    for arg in &mut args.args {
                        match arg {
                            GenericArgument::Lifetime(lt) if lt.ident == "_" => {
                                *lt = target.clone();
                            }
                            GenericArgument::Type(inner) => fill_elided_output_ty(inner, target),
                            GenericArgument::Lifetime(_)
                            | GenericArgument::Const(_)
                            | GenericArgument::AssocType(_)
                            | GenericArgument::AssocConst(_)
                            | GenericArgument::Constraint(_)
                            | _ => {}
                        }
                    }
                }
            }
        }
        Type::FnPtr(_)
        | Type::ImplTrait(_)
        | Type::Infer(_)
        | Type::Macro(_)
        | Type::Never(_)
        | Type::TraitObject(_)
        | Type::Verbatim(_)
        | _ => {}
    }
}
