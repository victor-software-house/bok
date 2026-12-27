//! Checks used generic args on `Partial`.

use std::collections::BTreeSet;

use proc_macro2::{Spacing, TokenStream, TokenTree};
use quote::ToTokens as _;
use syn::{GenericParam, Generics, Result};

use super::parse::{PartialFieldShape, PartialFieldSpec};
use crate::error::MacroError;

enum ColonState {
    None,
    Single,
    Double,
}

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
        collect_from_tokens(ty.to_token_stream(), &mut used_idents, &mut used_lifetimes);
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

fn collect_from_tokens(
    stream: TokenStream,
    idents: &mut BTreeSet<String>,
    lifetimes: &mut BTreeSet<String>,
) {
    let mut iter = stream.into_iter().peekable();
    let mut colons = ColonState::None;
    while let Some(tree) = iter.next() {
        match tree {
            TokenTree::Punct(p) if p.as_char() == ':' => {
                colons = match (&colons, p.spacing()) {
                    (ColonState::None, Spacing::Joint) => ColonState::Single,
                    (ColonState::Single, _) => ColonState::Double,
                    _ => ColonState::None,
                };
            }
            TokenTree::Punct(p) if p.as_char() == '\'' && p.spacing() == Spacing::Joint => {
                colons = ColonState::None;
                if let Some(TokenTree::Ident(lt)) = iter.next() {
                    lifetimes.insert(lt.to_string());
                }
            }
            TokenTree::Ident(id) => {
                let after_path_sep = matches!(colons, ColonState::Double);
                colons = ColonState::None;
                let is_named_binding = matches!(
                    iter.peek(),
                    Some(TokenTree::Punct(p))
                        if p.spacing() == Spacing::Alone && matches!(p.as_char(), '=' | ':')
                );
                if !after_path_sep && !is_named_binding {
                    idents.insert(id.to_string());
                }
            }
            TokenTree::Group(g) => {
                colons = ColonState::None;
                collect_from_tokens(g.stream(), idents, lifetimes);
            }
            TokenTree::Punct(_) | TokenTree::Literal(_) => {
                colons = ColonState::None;
            }
        }
    }
}
