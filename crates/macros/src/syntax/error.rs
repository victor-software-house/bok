//! Compile-time errors for `bok-macros`.
//!
//! All parse, check, and config errors go through [`MacroError`] so messages
//! stay clear, short, and lowercase in `rustc`.

pub(crate) mod suggest;

use std::fmt;

use proc_macro2::Span;
use syn::Error as SynError;
use thiserror::Error;

#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
const AMBIGUOUS_BUILDER_AFFIX_HELP: &str =
    "use explicit `setter_prefix`/`no_setter_prefix` or `getter_prefix`/`no_getter_prefix`";

/// Compile-time error turned into [`syn::Error`].
#[derive(Debug, Error)]
pub(crate) enum MacroError {
    /// Unknown keyword inside a `#[bok(...)]` scope.
    #[error(
        "unknown `#[bok({option})]` option on {target}{}",
        SuggestHint::new(option, expected)
    )]
    UnknownOption {
        option: String,
        target: &'static str,
        expected: &'static [&'static str],
        span: Span,
    },
    /// Duplicate or clashing option in one attribute scope.
    #[error("duplicate or conflicting `#[bok({group})]` option")]
    DuplicateOption { group: &'static str, span: Span },
    /// Two clashing options on the same item or field.
    #[cfg(any(
        feature = "with",
        feature = "getter",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml",
        feature = "partial"
    ))]
    #[error("`{left}` cannot be combined with `{right}`")]
    Conflict {
        left: &'static str,
        right: &'static str,
        span: Span,
    },
    /// A derive-specific option placed at struct or field top level instead of
    /// its owning derive scope.
    #[cfg(any(
        feature = "with",
        feature = "getter",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml",
        feature = "partial"
    ))]
    #[error(
        "`{key}` must be scoped to its owning derive{}",
        HelpLine::required(help)
    )]
    UnscopedOption {
        key: String,
        help: &'static str,
        span: Span,
    },
    /// Ambiguous bare `prefix`/`no_prefix` inside a `Builder` scope.
    #[cfg(any(
        feature = "with",
        feature = "getter",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml",
        feature = "partial"
    ))]
    #[error(
        "ambiguous `{key}` on `Builder`{}",
        HelpLine::required(AMBIGUOUS_BUILDER_AFFIX_HELP)
    )]
    AmbiguousBuilderAffix { key: String, span: Span },
    /// A nested derive scope inside another derive scope.
    #[cfg(any(
        feature = "with",
        feature = "getter",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml",
        feature = "partial"
    ))]
    #[error("nested `#[bok({scope}(...))]` scope is not allowed inside another derive scope")]
    NestedScope { scope: String, span: Span },
    /// Empty or invalid affix string literal.
    #[error("invalid `{option}`: {reason}{}", HelpLine::optional(*help))]
    InvalidAffix {
        option: &'static str,
        reason: &'static str,
        help: Option<&'static str>,
        span: Span,
    },
    /// Invalid option value or syntax inside a `#[bok(...)]` clause.
    #[error("{message}{}", HelpLine::optional(*help))]
    InvalidUsage {
        message: String,
        help: Option<&'static str>,
        span: Span,
    },
    /// Unknown key in `[package.metadata.bok]` or external `bok.toml`.
    #[error("unknown `{section}` key `{key}`{}", SuggestHint::new(key, allowed))]
    UnknownConfigKey {
        key: String,
        section: String,
        allowed: &'static [&'static str],
        span: Span,
    },
    /// Invalid value or conflicting pair in crate config TOML.
    #[error("invalid `{section}`: {detail}{}", HelpLine::optional(help.as_deref()))]
    InvalidConfig {
        section: String,
        detail: String,
        help: Option<String>,
        span: Span,
    },
}

impl MacroError {
    pub(crate) fn span(&self) -> Span {
        match self {
            Self::UnknownOption {
                span,
                option: _,
                target: _,
                expected: _,
            }
            | Self::DuplicateOption { span, group: _ }
            | Self::InvalidAffix {
                span,
                option: _,
                reason: _,
                help: _,
            }
            | Self::InvalidUsage {
                span,
                message: _,
                help: _,
            }
            | Self::UnknownConfigKey {
                span,
                key: _,
                section: _,
                allowed: _,
            }
            | Self::InvalidConfig {
                span,
                section: _,
                detail: _,
                help: _,
            } => *span,
            #[cfg(any(
                feature = "with",
                feature = "getter",
                feature = "builder",
                feature = "defaults-toml",
                feature = "defaults-yaml",
                feature = "partial"
            ))]
            Self::UnscopedOption {
                span,
                key: _,
                help: _,
            }
            | Self::AmbiguousBuilderAffix { span, key: _ }
            | Self::NestedScope { span, scope: _ }
            | Self::Conflict {
                span,
                left: _,
                right: _,
            } => *span,
        }
    }

    pub(crate) fn into_syn(self) -> SynError {
        SynError::new(self.span(), self)
    }
}

impl From<MacroError> for SynError {
    fn from(err: MacroError) -> Self {
        err.into_syn()
    }
}

struct SuggestHint<'a> {
    input: &'a str,
    candidates: &'a [&'static str],
}

impl<'a> SuggestHint<'a> {
    const fn new(input: &'a str, candidates: &'a [&'static str]) -> Self {
        Self { input, candidates }
    }
}

impl fmt::Display for SuggestHint<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(candidate) = suggest::closest(self.input, self.candidates) {
            write!(f, "; did you mean `{candidate}`?")?;
        }
        Ok(())
    }
}

struct HelpLine<'a>(Option<&'a str>);

impl<'a> HelpLine<'a> {
    #[cfg(any(
        feature = "with",
        feature = "getter",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml",
        feature = "partial"
    ))]
    const fn required(tip: &'a str) -> Self {
        Self(Some(tip))
    }

    const fn optional(tip: Option<&'a str>) -> Self {
        Self(tip)
    }
}

impl fmt::Display for HelpLine<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(tip) = self.0 {
            writeln!(f)?;
            write!(f, "help: {tip}")?;
        }
        Ok(())
    }
}

/// Merges one `syn::Error` into `slot` so one pass reports all errors.
pub(crate) fn combine_error(slot: &mut Option<SynError>, err: SynError) {
    match slot {
        Some(existing) => existing.combine(err),
        None => *slot = Some(err),
    }
}
