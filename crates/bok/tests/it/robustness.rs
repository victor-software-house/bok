//! Robustness, hygiene, strict-lint, edge-case, and UI tests across all
//! derives.

#[cfg(all(
    feature = "builder",
    feature = "with",
    feature = "getters",
    feature = "enum-str"
))]
mod compile_fail;
#[cfg(all(feature = "builder", feature = "enum-str"))]
mod edges;
#[cfg(all(
    feature = "builder",
    feature = "with",
    feature = "getters",
    feature = "enum-str"
))]
mod hygiene;
#[cfg(all(
    feature = "builder",
    feature = "with",
    feature = "getters",
    feature = "enum-str"
))]
mod strict;
