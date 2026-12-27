//! Generated `#[bok(...)]` atoms and AST parsers from `grammar.toml`.

pub(crate) mod atoms;
#[cfg(feature = "enum-str")]
pub(crate) mod enum_grammar;
#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) mod field_grammar;
#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) mod struct_grammar;
#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) mod sub_grammars;
