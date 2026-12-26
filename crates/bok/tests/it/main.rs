//! Integration tests for `bok`.

#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
mod defaults;
#[cfg(feature = "enum-str")]
mod enum_str;
#[cfg(feature = "with")]
mod with;
