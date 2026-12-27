//! Unified, mutually exclusive struct-level field selection (`only`,
//! `only(a, b)`, `except(a, b)`) shared across all struct derives.

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::Span;
use syn::ext::IdentExt;
use syn::parse::ParseStream;
use syn::punctuated::Punctuated;
use syn::token::Paren;
use syn::{Error, Field, Ident, Result, Token, parenthesized};

use super::meta::{NamedField, raw_stem};
use crate::error::{MacroError, combine_error, suggest};

/// Mutually exclusive field selection policy for one derive on a struct.
#[derive(Clone, Default)]
pub(crate) enum FieldSelection {
    /// Include every field unless individually skipped via `<derive>(skip)`.
    #[default]
    All,
    /// Exclude only the named fields (`except(a, b)`).
    Except(BTreeMap<String, Span>),
    /// Include only the named fields (`only(a, b)`).
    OnlyNamed(BTreeMap<String, Span>),
    /// Include only fields explicitly annotated with `#[bok(<derive>)]` or
    /// `#[bok(<derive>(...))]` (`only`).
    OnlyMarked(Span),
}

/// Per-field inclusion and skip markers recorded while parsing `#[bok(...)]`.
#[derive(Clone, Copy, Default)]
pub(crate) struct FieldMarkState {
    pub(crate) scope_present: bool,
    pub(crate) bare_span: Option<Span>,
    pub(crate) skip_span: Option<Span>,
}

impl FieldMarkState {
    /// Records one occurrence of a derive scope (`#[bok(<derive>)]` or
    /// `#[bok(<derive>(...))]`).
    pub(crate) fn record_scope<T>(&mut self, clauses: &[T], span: Span) {
        self.scope_present = true;
        if clauses.is_empty() {
            self.bare_span.get_or_insert(span);
        }
    }
}

/// Whether a struct field is included or excluded by [`FieldSelection`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldInclusion {
    Included,
    Excluded,
}

#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
impl FieldInclusion {
    pub(crate) const fn is_included(self) -> bool {
        matches!(self, Self::Included)
    }
}

/// One parsed struct field paired with its resolved inclusion outcome.
pub(crate) struct SelectedField<'a, T> {
    pub(crate) field: &'a Field,
    pub(crate) ident: &'a Ident,
    pub(crate) opts: T,
    pub(crate) inclusion: FieldInclusion,
}

impl FieldSelection {
    /// Parses every named field once, validates struct-level `only`/`except`
    /// selection, and returns each field paired with its inclusion outcome.
    pub(crate) fn select_fields<'a, T>(
        &self,
        fields: &[NamedField<'a>],
        derive_scope: &'static str,
        parse: impl Fn(&'a Field) -> Result<T>,
        mark_state: impl Fn(&T) -> FieldMarkState,
    ) -> Result<Vec<SelectedField<'a, T>>> {
        let mut parsed = Vec::with_capacity(fields.len());
        let mut marked = BTreeSet::new();
        let mut errors: Option<Error> = None;

        for &NamedField { field, ident } in fields {
            match parse(field) {
                Ok(opts) => {
                    if mark_state(&opts).scope_present {
                        marked.insert(raw_stem(ident));
                    }
                    parsed.push((field, ident, opts));
                }
                Err(err) => combine_error(&mut errors, err),
            }
        }
        if let Err(err) = self.validate_struct(fields, derive_scope, &marked) {
            combine_error(&mut errors, err);
        }

        let mut selected = Vec::with_capacity(parsed.len());
        for (field, ident, opts) in parsed {
            match self.resolve_field(ident, mark_state(&opts), derive_scope) {
                Ok(inclusion) => selected.push(SelectedField {
                    field,
                    ident,
                    opts,
                    inclusion,
                }),
                Err(err) => combine_error(&mut errors, err),
            }
        }
        if let Some(err) = errors {
            return Err(err);
        }
        Ok(selected)
    }

    fn validate_struct(
        &self,
        fields: &[NamedField<'_>],
        derive_scope: &'static str,
        marked: &BTreeSet<String>,
    ) -> Result<()> {
        match self {
            Self::All => Ok(()),
            Self::Except(names) | Self::OnlyNamed(names) => {
                let known: BTreeSet<String> =
                    fields.iter().map(|entry| raw_stem(entry.ident)).collect();
                let known_refs: Vec<&str> = known.iter().map(String::as_str).collect();
                let mode_label = match self {
                    Self::Except(_) => "except",
                    Self::OnlyNamed(_) => "only",
                    Self::All | Self::OnlyMarked(_) => return Ok(()),
                };
                let mut errors: Option<Error> = None;
                for (name, span) in names {
                    if !known.contains(name) {
                        let hint = suggest::suffix(name, &known_refs);
                        combine_error(
                            &mut errors,
                            MacroError::InvalidUsage {
                                message: format!(
                                    "unknown field `{name}` in `#[bok({derive_scope}({mode_label}(...)))]`{hint}"
                                ),
                                help: None,
                                span: *span,
                            }
                            .into(),
                        );
                    }
                }
                if let Some(err) = errors {
                    return Err(err);
                }
                Ok(())
            }
            Self::OnlyMarked(span) => {
                if marked.is_empty() {
                    return Err(MacroError::InvalidUsage {
                        message: format!(
                            "`#[bok({derive_scope}(only))]` selected zero fields"
                        ),
                        help: Some(
                            "mark included fields with `#[bok(<derive>)]` or `#[bok(<derive>(...))]`, or pass explicit field names in `only(a, b)`",
                        ),
                        span: *span,
                    }
                    .into());
                }
                Ok(())
            }
        }
    }

    fn resolve_field(
        &self,
        ident: &Ident,
        state: FieldMarkState,
        derive_scope: &'static str,
    ) -> Result<FieldInclusion> {
        let stem = raw_stem(ident);
        let to_inclusion = |kept: bool| {
            if kept { FieldInclusion::Included } else { FieldInclusion::Excluded }
        };
        match self {
            Self::All => {
                if let Some(span) = state.bare_span {
                    return Err(MacroError::InvalidUsage {
                        message: format!(
                            "bare `#[bok({derive_scope})]` on `{stem}` requires `#[bok({derive_scope}(only))]` on the struct"
                        ),
                        help: Some(
                            "add `only` on the struct for field-level opt-in, or remove the bare marker",
                        ),
                        span,
                    }
                    .into());
                }
                Ok(to_inclusion(state.skip_span.is_none()))
            }
            Self::Except(excluded) => {
                if let Some(span) = state.bare_span {
                    return Err(MacroError::InvalidUsage {
                        message: format!(
                            "bare `#[bok({derive_scope})]` cannot be combined with `except(...)`"
                        ),
                        help: Some("remove the bare marker or switch to `only`"),
                        span,
                    }
                    .into());
                }
                if let Some(span) = state.skip_span {
                    return Err(MacroError::Conflict {
                        left: "skip",
                        right: "except(...)",
                        span,
                    }
                    .into());
                }
                Ok(to_inclusion(!excluded.contains_key(&stem)))
            }
            Self::OnlyNamed(included) => {
                if let Some(span) = state.bare_span {
                    return Err(MacroError::InvalidUsage {
                        message: format!(
                            "bare `#[bok({derive_scope})]` cannot be combined with `only(...)`"
                        ),
                        help: Some("list the field inside `only(...)` or switch to bare `only`"),
                        span,
                    }
                    .into());
                }
                if let Some(span) = state.skip_span {
                    return Err(MacroError::Conflict {
                        left: "skip",
                        right: "only(...)",
                        span,
                    }
                    .into());
                }
                Ok(to_inclusion(included.contains_key(&stem)))
            }
            Self::OnlyMarked(_) => {
                if let Some(span) = state.skip_span {
                    return Err(MacroError::Conflict {
                        left: "skip",
                        right: "only",
                        span,
                    }
                    .into());
                }
                Ok(to_inclusion(state.scope_present))
            }
        }
    }
}

/// Parses `only` (field-marked opt-in) or `only(a, b)` (named allow-list).
pub(crate) fn parse_only_selection(span: Span, input: ParseStream<'_>) -> Result<FieldSelection> {
    if !input.peek(Paren) {
        return Ok(FieldSelection::OnlyMarked(span));
    }
    let fields = parse_field_ident_list(span, input, "only")?;
    Ok(FieldSelection::OnlyNamed(fields))
}

/// Parses `except(a, b)` (named exclusion list).
pub(crate) fn parse_except_selection(span: Span, input: ParseStream<'_>) -> Result<FieldSelection> {
    if !input.peek(Paren) {
        return Err(MacroError::InvalidUsage {
            message: String::from(
                "`except` requires a field list such as `except(field_a, field_b)`",
            ),
            help: None,
            span,
        }
        .into());
    }
    let fields = parse_field_ident_list(span, input, "except")?;
    Ok(FieldSelection::Except(fields))
}

fn parse_field_ident_list(
    span: Span,
    input: ParseStream<'_>,
    label: &'static str,
) -> Result<BTreeMap<String, Span>> {
    let content;
    parenthesized!(content in input);
    let idents = Punctuated::<Ident, Token![,]>::parse_terminated_with(&content, Ident::parse_any)?;
    if idents.is_empty() {
        return Err(MacroError::InvalidUsage {
            message: format!("`{label}(...)` requires at least one field name"),
            help: None,
            span,
        }
        .into());
    }
    let mut out = BTreeMap::new();
    for ident in idents {
        let stem = raw_stem(&ident);
        if out.insert(stem.clone(), ident.span()).is_some() {
            return Err(MacroError::InvalidUsage {
                message: format!("duplicate field `{stem}` in `{label}(...)`"),
                help: None,
                span: ident.span(),
            }
            .into());
        }
    }
    Ok(out)
}
