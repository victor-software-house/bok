//! Built-in defaults generated from `codegen/schema/defaults.toml`.

#[rustfmt::skip]
mod generated;
#[cfg(test)]
mod tests;

#[cfg(any(feature = "with", feature = "getter", feature = "builder"))]
pub(crate) use self::generated::is_reserved_bare;
#[cfg(feature = "builder")]
pub(crate) use self::generated::is_reserved_builder_field;
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) use self::generated::{AppendMethod, ContainerArity, append_method, container_arity};
pub(crate) use self::generated::{CaseRule, naming};
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
pub(crate) use self::generated::{DURATION_SPECS, DurationSpec, format_canonical};
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) use self::generated::{LeafClass, leaf_class};
