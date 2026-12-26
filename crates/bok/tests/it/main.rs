//! Integration tests for `bok`.

#[cfg(feature = "builder")]
mod builder;
#[cfg(feature = "builder")]
mod compile_fail;
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
mod defaults;
#[cfg(feature = "enum-str")]
mod enum_str;
#[cfg(feature = "builder")]
mod fn_builder;
#[cfg(feature = "getters")]
mod getters;
#[cfg(feature = "with")]
mod with;
