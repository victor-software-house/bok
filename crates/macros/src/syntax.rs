//! Shared syntax, naming, and setter helpers for `bok` derives.

#[cfg(any(feature = "enum-str", feature = "builder"))]
pub(crate) mod case;
#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) mod classify;
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) mod setter;
#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) mod suggest;
