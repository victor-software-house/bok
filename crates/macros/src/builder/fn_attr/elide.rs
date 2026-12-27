//! Names elided refs in `#[bok::builder]` args.

use std::collections::BTreeSet;

use proc_macro2::Span;
use syn::punctuated::Punctuated;
use syn::{
    GenericArgument, GenericParam, Generics, Lifetime, LifetimeParam, Path, PathArguments,
    ReturnType, Token, Type, TypeParamBound,
};

/// Names elided refs and binds return refs.
pub(super) struct LifetimeElider {
    next_index: usize,
    used_names: BTreeSet<String>,
    pub(super) synthetic: Vec<Lifetime>,
    pub(super) input_lifetimes: Vec<Lifetime>,
}

impl LifetimeElider {
    pub(super) fn new(existing: &[&Generics]) -> Self {
        let mut used_names = BTreeSet::new();
        for generics in existing {
            for param in &generics.params {
                if let GenericParam::Lifetime(lt) = param {
                    used_names.insert(lt.lifetime.ident.to_string());
                }
            }
        }
        Self {
            next_index: 0,
            used_names,
            synthetic: Vec::new(),
            input_lifetimes: Vec::new(),
        }
    }

    pub(super) fn fresh_named(&mut self, base: &str, span: Span) -> Lifetime {
        let stem = base.strip_prefix('\'').unwrap_or(base);
        let chosen = if self.used_names.insert(stem.to_owned()) {
            format!("'{stem}")
        } else {
            let mut idx = 1_usize;
            loop {
                let candidate = format!("{stem}_{idx}");
                if self.used_names.insert(candidate.clone()) {
                    break format!("'{candidate}");
                }
                idx += 1;
            }
        };
        let lt = Lifetime::new(&chosen, span);
        self.synthetic.push(lt.clone());
        self.record_input(&lt);
        lt
    }

    fn fresh_arg(&mut self, span: Span) -> Lifetime {
        loop {
            let index = self.next_index;
            self.next_index += 1;
            let stem = format!("__bok_{index}");
            if self.used_names.insert(stem.clone()) {
                let lt = Lifetime::new(&format!("'{stem}"), span);
                self.synthetic.push(lt.clone());
                self.record_input(&lt);
                return lt;
            }
        }
    }

    pub(super) fn record_input(&mut self, lt: &Lifetime) {
        if lt.ident != "static" && !self.input_lifetimes.iter().any(|seen| seen == lt) {
            self.input_lifetimes.push(lt.clone());
        }
    }

    /// Replaces elided lifetimes in one input param with fresh names.
    pub(super) fn elide_input_ty(&mut self, ty: &mut Type) {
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
            Type::TraitObject(node) => self.elide_input_bounds(&mut node.bounds),
            Type::Path(node) => {
                if let Some(qself) = &mut node.qself {
                    self.elide_input_ty(&mut qself.ty);
                }
                self.elide_input_path(&mut node.path);
            }
            Type::FnPtr(_)
            | Type::ImplTrait(_)
            | Type::Infer(_)
            | Type::Macro(_)
            | Type::Never(_)
            | Type::Verbatim(_)
            | _ => {}
        }
    }

    fn elide_input_path(&mut self, path: &mut Path) {
        for seg in &mut path.segments {
            match &mut seg.arguments {
                PathArguments::None => {}
                PathArguments::AngleBracketed(args) => {
                    for arg in &mut args.args {
                        match arg {
                            GenericArgument::Lifetime(lt) if lt.ident == "_" => {
                                *lt = self.fresh_arg(lt.span());
                            }
                            GenericArgument::Lifetime(lt) => self.record_input(lt),
                            GenericArgument::Type(inner) => self.elide_input_ty(inner),
                            GenericArgument::AssocType(assoc) => self.elide_input_ty(&mut assoc.ty),
                            GenericArgument::Constraint(constraint) => {
                                self.elide_input_bounds(&mut constraint.bounds);
                            }
                            GenericArgument::Const(_) | GenericArgument::AssocConst(_) | _ => {}
                        }
                    }
                }
                PathArguments::Parenthesized(args) => {
                    for input in &mut args.inputs {
                        self.elide_input_ty(&mut input.ty);
                    }
                    if let ReturnType::Type(_, out) = &mut args.output {
                        self.elide_input_ty(out);
                    }
                }
            }
        }
    }

    fn elide_input_bounds(&mut self, bounds: &mut Punctuated<TypeParamBound, Token![+]>) {
        for bound in bounds {
            match bound {
                TypeParamBound::Lifetime(lt) if lt.ident == "_" => {
                    *lt = self.fresh_arg(lt.span());
                }
                TypeParamBound::Lifetime(lt) => self.record_input(lt),
                TypeParamBound::Trait(trait_bound) => self.elide_input_path(&mut trait_bound.path),
                TypeParamBound::PreciseCapture(_) | TypeParamBound::Verbatim(_) | _ => {}
            }
        }
    }

    /// Binds elided lifetimes in the return signature per Rust elision rules.
    pub(super) fn bind_return_ty(&self, ret: &mut ReturnType, receiver_lt: Option<&Lifetime>) {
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
    pub(super) fn prepend_synthetic(&self, generics: &mut Generics) {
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
        Type::ImplTrait(node) => fill_elided_output_bounds(&mut node.bounds, target),
        Type::TraitObject(node) => fill_elided_output_bounds(&mut node.bounds, target),
        Type::Path(node) => {
            if let Some(qself) = &mut node.qself {
                fill_elided_output_ty(&mut qself.ty, target);
            }
            fill_elided_output_path(&mut node.path, target);
        }
        Type::FnPtr(_)
        | Type::Infer(_)
        | Type::Macro(_)
        | Type::Never(_)
        | Type::Verbatim(_)
        | _ => {}
    }
}

fn fill_elided_output_path(path: &mut Path, target: &Lifetime) {
    for seg in &mut path.segments {
        match &mut seg.arguments {
            PathArguments::None => {}
            PathArguments::AngleBracketed(args) => {
                for arg in &mut args.args {
                    match arg {
                        GenericArgument::Lifetime(lt) if lt.ident == "_" => {
                            *lt = target.clone();
                        }
                        GenericArgument::Type(inner) => fill_elided_output_ty(inner, target),
                        GenericArgument::AssocType(assoc) => {
                            fill_elided_output_ty(&mut assoc.ty, target);
                        }
                        GenericArgument::Constraint(constraint) => {
                            fill_elided_output_bounds(&mut constraint.bounds, target);
                        }
                        GenericArgument::Lifetime(_)
                        | GenericArgument::Const(_)
                        | GenericArgument::AssocConst(_)
                        | _ => {}
                    }
                }
            }
            PathArguments::Parenthesized(args) => {
                for input in &mut args.inputs {
                    fill_elided_output_ty(&mut input.ty, target);
                }
                if let ReturnType::Type(_, out) = &mut args.output {
                    fill_elided_output_ty(out, target);
                }
            }
        }
    }
}

fn fill_elided_output_bounds(
    bounds: &mut Punctuated<TypeParamBound, Token![+]>,
    target: &Lifetime,
) {
    for bound in bounds {
        match bound {
            TypeParamBound::Lifetime(lt) if lt.ident == "_" => *lt = target.clone(),
            TypeParamBound::Trait(trait_bound) => {
                fill_elided_output_path(&mut trait_bound.path, target);
            }
            TypeParamBound::Lifetime(_)
            | TypeParamBound::PreciseCapture(_)
            | TypeParamBound::Verbatim(_)
            | _ => {}
        }
    }
}
