//! Type-pattern matching for `#[bok(on(TypePattern, ...))]`.

#[cfg(any(feature = "with", feature = "builder"))]
use syn::{PathArguments, TypePath};
use syn::{Result, Token, Type, parse::ParseStream, spanned::Spanned};

#[cfg(feature = "builder")]
use crate::attr::OverwritePolicy;
#[cfg(feature = "builder")]
use crate::attr::atoms::OverwriteAtom;
#[cfg(any(feature = "with", feature = "builder"))]
use crate::attr::atoms::{BoolAtom, InputConvAtom};
#[cfg(any(feature = "with", feature = "builder"))]
use crate::attr::{AttrSlot, BoolPolicy, FieldConv, IntoPolicy};
#[cfg(any(feature = "with", feature = "builder"))]
use crate::classify::{peel_parens, type_args};
use crate::{attr::sub_grammars::OnClause, error::MacroError};

/// Policies applied by one `#[bok(on(TypePattern, ...))]` rule.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone, Default)]
pub(crate) struct OnPolicies {
    pub(crate) into: Option<IntoPolicy>,
    pub(crate) bool_policy: Option<BoolPolicy>,
    pub(crate) required: bool,
    #[cfg(feature = "builder")]
    pub(crate) overwrite: Option<OverwritePolicy>,
    #[cfg(feature = "builder")]
    pub(crate) default: bool,
    pub(crate) iter: bool,
    pub(crate) conv: Option<FieldConv>,
}

/// One parsed `#[bok(on(TypePattern, ...))]` rule.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone)]
pub(crate) struct OnRule {
    pub(crate) pattern: Type,
    pub(crate) policies: OnPolicies,
}

/// Parses the contents of `on(TypePattern, clause1, clause2, ...)`.
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) fn parse_on_rule(input: ParseStream<'_>) -> Result<OnRule> {
    let pattern: Type = input.parse()?;
    let mut into: AttrSlot<IntoPolicy> = AttrSlot::default();
    let mut bool_policy: AttrSlot<BoolPolicy> = AttrSlot::default();
    let mut required: AttrSlot<()> = AttrSlot::default();
    #[cfg(feature = "builder")]
    let mut overwrite: AttrSlot<OverwritePolicy> = AttrSlot::default();
    let mut default: AttrSlot<()> = AttrSlot::default();
    let mut iter: AttrSlot<()> = AttrSlot::default();
    let mut conv: AttrSlot<FieldConv> = AttrSlot::default();
    let mut saw_clause = false;

    while input.peek(Token![,]) {
        let _comma: Token![,] = input.parse()?;
        if input.is_empty() {
            break;
        }
        saw_clause = true;
        match input.parse::<OnClause>()? {
            OnClause::Input(InputConvAtom(policy, span)) => {
                into.set(policy, span, "on(into/exact)")?;
            }
            OnClause::Bool(BoolAtom(policy, span)) => {
                bool_policy.set(policy, span, "on(flag/bool_param)")?;
            }
            #[cfg(feature = "builder")]
            OnClause::Overwrite(OverwriteAtom(policy, span)) => {
                overwrite.set(policy, span, "on(overwritable/no_overwritable)")?;
            }
            OnClause::Required(span) => required.set_flag(span, "on(required)")?,
            OnClause::Default(span) => default.set_flag(span, "on(default)")?,
            OnClause::Iter(span) => iter.set_flag(span, "on(iter)")?,
            OnClause::TryInto(span) => {
                conv.set(FieldConv::TryInto, span, "on(try_into/from_str/clone)")?;
            }
            OnClause::FromStr(span) => {
                conv.set(FieldConv::FromStr, span, "on(try_into/from_str/clone)")?;
            }
            OnClause::Clone(span) => {
                conv.set(FieldConv::Clone, span, "on(try_into/from_str/clone)")?;
            }
            #[cfg(not(feature = "builder"))]
            OnClause::Inactive => {}
        }
    }

    if !saw_clause {
        Err(MacroError::InvalidUsage {
            message: String::from(
                "`#[bok(on(TypePattern, ...))]` requires at least one option after the type pattern",
            ),
            help: None,
            span: pattern.span(),
        }
        .into())
    } else if let (Some(conv_span), Some(_)) = (conv.span(), into.span()) {
        Err(MacroError::Conflict {
            left: "on(try_into/from_str/clone)",
            right: "into/exact",
            span: conv_span,
        }
        .into())
    } else if let (Some(conv_span), Some(_)) = (conv.span(), iter.span()) {
        Err(MacroError::Conflict {
            left: "on(try_into/from_str/clone)",
            right: "iter",
            span: conv_span,
        }
        .into())
    } else if let (Some(req_span), Some(_)) = (required.span(), default.span()) {
        Err(MacroError::Conflict {
            left: "on(required)",
            right: "default",
            span: req_span,
        }
        .into())
    } else {
        Ok(OnRule {
            pattern,
            policies: OnPolicies {
                into: into.copied(),
                bool_policy: bool_policy.copied(),
                required: required.is_set(),
                #[cfg(feature = "builder")]
                overwrite: overwrite.copied(),
                #[cfg(feature = "builder")]
                default: default.is_set(),
                iter: iter.is_set(),
                conv: conv.get().cloned(),
            },
        })
    }
}

/// Validates `on(TypePattern, ...)` syntax when setter derives are disabled.
#[cfg(not(any(feature = "with", feature = "builder")))]
pub(crate) fn validate_on_rule(input: ParseStream<'_>) -> Result<()> {
    let pattern: Type = input.parse()?;
    let mut saw_clause = false;
    while input.peek(Token![,]) {
        let _comma: Token![,] = input.parse()?;
        if input.is_empty() {
            break;
        }
        saw_clause = true;
        let _ = input.parse::<OnClause>()?;
    }
    if !saw_clause {
        return Err(MacroError::InvalidUsage {
            message: String::from(
                "`#[bok(on(TypePattern, ...))]` requires at least one option after the type pattern",
            ),
            help: None,
            span: pattern.span(),
        }
        .into());
    }
    Ok(())
}

/// Returns `true` when `ty` matches `pattern` structurally.
#[cfg(any(feature = "with", feature = "builder"))]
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
                    .all(|(pat_elem, ty_elem)| matches_type_pattern(pat_elem, ty_elem))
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

#[cfg(any(feature = "with", feature = "builder"))]
fn matches_path_pattern(pat: &TypePath, ty: &TypePath) -> bool {
    match (
        pat.qself.is_none() && ty.qself.is_none(),
        pat.path.segments.last(),
        ty.path.segments.last(),
    ) {
        (true, Some(pat_seg), Some(ty_seg)) if pat_seg.ident == ty_seg.ident => {
            match (&pat_seg.arguments, &ty_seg.arguments) {
                (PathArguments::None, PathArguments::None) => true,
                (PathArguments::AngleBracketed(_), PathArguments::AngleBracketed(_)) => {
                    let mut pat_types = type_args(pat_seg);
                    let mut ty_types = type_args(ty_seg);
                    loop {
                        match (pat_types.next(), ty_types.next()) {
                            (Some(pat_elem), Some(ty_elem)) => {
                                if !matches_type_pattern(pat_elem, ty_elem) {
                                    return false;
                                }
                            }
                            (None, None) => return true,
                            (Some(_), None) | (None, Some(_)) => return false,
                        }
                    }
                }
                (
                    PathArguments::None
                    | PathArguments::AngleBracketed(_)
                    | PathArguments::Parenthesized(_),
                    _,
                ) => false,
            }
        }
        _ => false,
    }
}
