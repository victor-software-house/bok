//! Static declarative data embedded in `bok-macros`.

/// Built-in syntactic default tables for `bok` derives (`With`, `Getters`,
/// `Builder`).
pub(crate) const DEFAULTS_TOML: &str = include_str!("assets/defaults.toml");
