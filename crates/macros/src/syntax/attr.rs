//! Shared `#[bok(...)]` grammar, option enums, and item helpers for `bok`.

#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) mod complex;
#[cfg(any(feature = "with", feature = "getter", feature = "builder"))]
mod container;
#[cfg(any(feature = "with", feature = "getter", feature = "builder"))]
mod field;
#[rustfmt::skip]
pub(crate) mod generated;
mod meta;
pub(crate) mod parse;
pub(crate) mod policies;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) mod selection;

#[cfg(any(feature = "with", feature = "getter", feature = "builder"))]
pub(crate) use self::container::StructOptions;
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) use self::field::FieldMode;
#[cfg(any(feature = "with", feature = "getter", feature = "builder"))]
pub(crate) use self::field::FieldOptions;
#[cfg(any(
    feature = "with",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) use self::generated::atoms;
#[cfg(feature = "enum-str")]
pub(crate) use self::generated::enum_grammar;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) use self::generated::sub_grammars;
#[cfg(any(
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) use self::generated::{field_grammar, struct_grammar};
#[cfg(feature = "builder")]
pub(crate) use self::meta::NamedField;
#[cfg(feature = "getter")]
pub(crate) use self::meta::affixed_ident;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "partial"
))]
pub(crate) use self::meta::cfg_attrs;
#[cfg(feature = "builder")]
pub(crate) use self::meta::cfg_pred;
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
pub(crate) use self::meta::emit_dep_track;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) use self::meta::named_fields;
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) use self::meta::prefixed_ident;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
pub(crate) use self::meta::raw_stem;
pub(crate) use self::meta::{deprecated_attrs, emit_dep_tracks, expect_deprecated_attr};
#[cfg(any(feature = "with", feature = "getter", feature = "builder"))]
pub(crate) use self::meta::{doc_paragraph, field_docs};
#[cfg(any(
    feature = "with",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) use self::parse::AttrSlot;
#[cfg(any(
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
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
#[cfg(feature = "partial")]
pub(crate) use self::policies::PartialNestedMode;
pub(crate) use self::policies::{
    BoolPolicy, BuilderGetterDefault, ConstMode, DefaultImplMode, EmitToggle, GetterReturn,
    IntoPolicy, MatchMode, MutPolicy, NestedDefault, OverwritePolicy, PrefixPolicy, ReceiverMode,
    ToBuilderMode, TrimMode, UnknownPolicy, WrapOptionMode,
};
#[cfg(feature = "builder")]
pub(crate) use self::policies::{
    BuilderDerives, BuilderGetterConfig, BuilderGetterToggle, IntoFutureMode, ParamMut,
};
#[cfg(any(feature = "with", feature = "builder"))]
pub(crate) use self::policies::{EachSpec, FieldConv, FieldReqPolicy};
#[cfg(any(
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) use self::selection::FieldInclusion;
#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "partial"
))]
pub(crate) use self::selection::{FieldMarkState, FieldSelection, SelectedField};

/// Marks which struct derive macro reads shared `#[bok(...)]` flags.
#[cfg(any(feature = "with", feature = "getter", feature = "builder"))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeriveTarget {
    #[cfg(feature = "with")]
    With,
    #[cfg(feature = "getter")]
    Getter,
    #[cfg(feature = "builder")]
    Builder,
}

#[cfg(feature = "with")]
pub(super) fn matches_with(target: DeriveTarget) -> bool {
    target == DeriveTarget::With
}

#[cfg(feature = "getter")]
pub(super) fn matches_getter(target: DeriveTarget) -> bool {
    target == DeriveTarget::Getter
}

#[cfg(feature = "builder")]
pub(super) fn matches_builder(target: DeriveTarget) -> bool {
    target == DeriveTarget::Builder
}

#[cfg(all(
    test,
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml",
    feature = "enum-str"
))]
mod tests;
