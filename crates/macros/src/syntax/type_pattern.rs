//! Type-pattern matching for `#[bok(on(TypePattern, ...))]`.

use syn::parse::ParseStream;
use syn::spanned::Spanned;
use syn::{Error, GenericArgument, Ident, PathArguments, Result, Token, Type, TypePath};

use crate::attr::{BoolPolicy, IntoPolicy, IterMode};

/// Policies applied by one `#[bok(on(TypePattern, ...))]` rule.
#[derive(Clone, Default)]
pub(crate) struct OnPolicies {
    pub(crate) into: Option<IntoPolicy>,
    pub(crate) bool_policy: Option<BoolPolicy>,
    pub(crate) required: bool,
    pub(crate) overwritable: bool,
    pub(crate) iter: Option<IterMode>,
    pub(crate) no_bool_setter: bool,
}

/// One parsed `#[bok(on(TypePattern, ...))]` rule.
#[derive(Clone)]
pub(crate) struct OnRule {
    pub(crate) pattern: Type,
    pub(crate) policies: OnPolicies,
}

/// Parses the contents of `on(TypePattern, opt1, opt2, ...)`.
pub(crate) fn parse_on_rule(input: ParseStream<'_>) -> Result<OnRule> {
    let pattern: Type = input.parse()?;
    let mut policies = OnPolicies::default();
    let mut saw_opt = false;

    while input.peek(Token![,]) {
        let _comma: Token![,] = input.parse()?;
        if input.is_empty() {
            break;
        }
        let ident: Ident = input.parse()?;
        let span = ident.span();
        saw_opt = true;
        match ident.to_string().as_str() {
            "into" => policies.into = Some(IntoPolicy::Into),
            "exact" => policies.into = Some(IntoPolicy::Exact),
            "flag" => policies.bool_policy = Some(BoolPolicy::Flag),
            "bool_param" => policies.bool_policy = Some(BoolPolicy::Param),
            "required" => policies.required = true,
            "overwritable" => policies.overwritable = true,
            "iter" => policies.iter = Some(IterMode::Exact),
            "iter_into" => policies.iter = Some(IterMode::Into),
            "no_bool_setter" => policies.no_bool_setter = true,
            other => {
                return Err(Error::new(
                    span,
                    format!(
                        "unsupported `#[bok(on(...))]` option `{other}`; expected one of: into, exact, flag, bool_param, required, overwritable, iter, iter_into, no_bool_setter"
                    ),
                ));
            }
        }
    }

    if !saw_opt {
        return Err(Error::new(
            pattern.span(),
            "`#[bok(on(TypePattern, ...))]` requires at least one option after the type pattern",
        ));
    }
    Ok(OnRule { pattern, policies })
}

/// Returns `true` when `ty` matches `pattern` structurally.
pub(crate) fn matches_type_pattern(pattern: &Type, ty: &Type) -> bool {
    let pattern = peel_parens(pattern);
    let ty = peel_parens(ty);
    match (pattern, ty) {
        (Type::Infer(_), _) => true,
        (Type::Reference(pat_ref), Type::Reference(ty_ref)) => {
            pat_ref.mutability.is_some() == ty_ref.mutability.is_some()
                && matches_type_pattern(&pat_ref.elem, &ty_ref.elem)
        }
        (Type::Slice(pat_slice), Type::Slice(ty_slice)) => {
            matches_type_pattern(&pat_slice.elem, &ty_slice.elem)
        }
        (Type::Array(pat_arr), Type::Array(ty_arr)) => {
            matches_type_pattern(&pat_arr.elem, &ty_arr.elem)
        }
        (Type::Tuple(pat_tup), Type::Tuple(ty_tup)) => {
            pat_tup.elems.len() == ty_tup.elems.len()
                && pat_tup
                    .elems
                    .iter()
                    .zip(&ty_tup.elems)
                    .all(|(p, t)| matches_type_pattern(p, t))
        }
        (Type::Path(pat_path), Type::Path(ty_path)) => matches_path_pattern(pat_path, ty_path),
        (
            Type::Path(_)
            | Type::Reference(_)
            | Type::Slice(_)
            | Type::Array(_)
            | Type::Tuple(_)
            | Type::FnPtr(_)
            | Type::ImplTrait(_)
            | Type::Macro(_)
            | Type::Never(_)
            | Type::Ptr(_)
            | Type::TraitObject(_)
            | Type::Verbatim(_)
            | Type::Paren(_)
            | Type::Group(_)
            | _,
            _,
        ) => false,
    }
}

fn peel_parens(ty: &Type) -> &Type {
    match ty {
        Type::Group(group) => peel_parens(&group.elem),
        Type::Paren(paren) => peel_parens(&paren.elem),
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
        | _ => ty,
    }
}

fn matches_path_pattern(pat: &TypePath, ty: &TypePath) -> bool {
    if pat.qself.is_some() || ty.qself.is_some() {
        return false;
    }
    let (Some(pat_seg), Some(ty_seg)) = (pat.path.segments.last(), ty.path.segments.last()) else {
        return false;
    };
    if pat_seg.ident != ty_seg.ident {
        return false;
    }
    match (&pat_seg.arguments, &ty_seg.arguments) {
        (PathArguments::None, PathArguments::None) => true,
        (PathArguments::AngleBracketed(pat_args), PathArguments::AngleBracketed(ty_args)) => {
            let pat_types: Vec<&Type> = pat_args
                .args
                .iter()
                .filter_map(|arg| match arg {
                    GenericArgument::Type(inner) => Some(inner),
                    GenericArgument::Lifetime(_)
                    | GenericArgument::Const(_)
                    | GenericArgument::AssocType(_)
                    | GenericArgument::AssocConst(_)
                    | GenericArgument::Constraint(_)
                    | _ => None,
                })
                .collect();
            let ty_types: Vec<&Type> = ty_args
                .args
                .iter()
                .filter_map(|arg| match arg {
                    GenericArgument::Type(inner) => Some(inner),
                    GenericArgument::Lifetime(_)
                    | GenericArgument::Const(_)
                    | GenericArgument::AssocType(_)
                    | GenericArgument::AssocConst(_)
                    | GenericArgument::Constraint(_)
                    | _ => None,
                })
                .collect();
            pat_types.len() == ty_types.len()
                && pat_types
                    .iter()
                    .zip(&ty_types)
                    .all(|(p, t)| matches_type_pattern(p, t))
        }
        (
            PathArguments::None
            | PathArguments::AngleBracketed(_)
            | PathArguments::Parenthesized(_),
            _,
        ) => false,
    }
}
