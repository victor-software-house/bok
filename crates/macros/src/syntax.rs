//! Shared helpers for parsing, options, names, and setters.

#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) mod attr;
#[cfg(any(
    feature = "enum-str",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) mod case;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) mod classify;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) mod config;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) mod defaults;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) mod error;
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) mod setter;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) mod type_pattern;
