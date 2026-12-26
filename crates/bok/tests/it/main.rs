//! Integration tests for `bok`.

#[cfg(feature = "builder")]
mod builder;
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
mod defaults;
#[cfg(feature = "enum-str")]
mod enum_str;
#[cfg(feature = "getters")]
mod getters;
#[cfg(feature = "with")]
mod with;
