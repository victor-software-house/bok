//! Shared `#[bok(...)]` grammar, option enums, and item helpers for `bok`.

#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) mod complex;
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
mod container;
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
mod field;
pub(crate) mod generated;
mod meta;
pub(crate) mod parse;
pub(crate) mod policies;

#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
pub(crate) use self::container::StructOptions;
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) use self::field::FieldMode;
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
pub(crate) use self::field::FieldOptions;
#[cfg(any(
    feature = "with",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) use self::generated::atoms;
#[cfg(feature = "enum-str")]
pub(crate) use self::generated::enum_grammar;
#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) use self::generated::sub_grammars;
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
pub(crate) use self::generated::{field_grammar, struct_grammar};
#[cfg(feature = "getters")]
pub(crate) use self::meta::affixed_ident;
#[cfg(feature = "builder")]
pub(crate) use self::meta::cfg_pred;
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) use self::meta::prefixed_ident;
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
pub(crate) use self::meta::{cfg_attrs, doc_paragraph, field_docs};
pub(crate) use self::meta::{deprecated_attrs, emit_dep_track, expect_deprecated_attr};
#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) use self::meta::{named_fields, raw_stem};
#[cfg(any(
    feature = "with",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) use self::parse::AttrSlot;
#[cfg(any(
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) use self::parse::parse_bok_attrs;
#[cfg(any(
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) use self::policies::DefaultFallback;
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
pub(crate) use self::policies::InlineMode;
pub(crate) use self::policies::{
    BoolPolicy, BuilderGetterDefault, ConstMode, DefaultImplMode, EmitToggle, GetterReturn,
    IntoPolicy, MatchMode, MutPolicy, NestedDefault, OverwritePolicy, PrefixPolicy, ReceiverMode,
    ToBuilderMode, TrimMode, UnknownPolicy,
};
#[cfg(feature = "builder")]
pub(crate) use self::policies::{
    BuilderDerives, BuilderGetterConfig, BuilderGetterToggle, IntoFutureMode, ParamMut,
};
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) use self::policies::{EachSpec, FieldConv, FieldReqPolicy};

/// Marks which struct derive macro reads shared `#[bok(...)]` flags.
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeriveTarget {
    #[cfg(feature = "with")]
    With,
    #[cfg(feature = "getters")]
    Getters,
    #[cfg(feature = "builder")]
    Builder,
}

#[cfg(feature = "with")]
pub(super) fn matches_with(target: DeriveTarget) -> bool {
    target == DeriveTarget::With
}

#[cfg(feature = "getters")]
pub(super) fn matches_getters(target: DeriveTarget) -> bool {
    target == DeriveTarget::Getters
}

#[cfg(feature = "builder")]
pub(super) fn matches_builder(target: DeriveTarget) -> bool {
    target == DeriveTarget::Builder
}

#[cfg(all(
    test,
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "enum-str"
))]
mod tests;
