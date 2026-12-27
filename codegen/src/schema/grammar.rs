//! Rust types for `codegen/schema/grammar.toml`.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Deserialize;

/// Shape of one shared keyword atom.
#[derive(Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AtomShape {
    /// Newtype struct `struct Foo(Inner, Span)`.
    Wrapper,
    /// Enum `enum Foo { Variant(..., Span) }`.
    Enum,
}

/// Target Rust module under `crates/macros/src/syntax/attr/generated/`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GrammarModule {
    /// Struct and `#[bok::builder]` function grammars.
    StructGrammar,
    /// Struct-field and function-arg grammars.
    FieldGrammar,
    /// `#[derive(bok::EnumStr)]` enum and variant grammars.
    EnumGrammar,
    /// Compound sub-grammars (`on`, `getter`, `derive`, etc.).
    SubGrammars,
}

impl GrammarModule {
    pub(crate) const fn file_stem(self) -> &'static str {
        match self {
            Self::StructGrammar => "struct_grammar",
            Self::FieldGrammar => "field_grammar",
            Self::EnumGrammar => "enum_grammar",
            Self::SubGrammars => "sub_grammars",
        }
    }
}

/// Root table for `codegen/schema/grammar.toml`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct GrammarSchema {
    /// Named Cargo `cfg(...)` aliases shared by atoms and grammars.
    pub(crate) cfgs: BTreeMap<String, String>,
    /// Shared keyword atoms used across grammars.
    pub(crate) atoms: Vec<AtomSchema>,
    /// Grammar enums that implement `syn::parse::Parse`.
    pub(crate) grammars: Vec<GrammarDefSchema>,
}

/// Shared atom parsed from one or more keywords.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AtomSchema {
    /// Rust type name for this atom.
    pub(crate) name: String,
    /// Doc comment for this Rust item.
    pub(crate) doc: String,
    /// Feature alias from `[cfgs]`.
    pub(crate) cfg: String,
    /// Whether this atom is a wrapper struct or an enum.
    pub(crate) shape: AtomShape,
    /// Inner payload type when `shape = "wrapper"`.
    pub(crate) inner_ty: Option<String>,
    /// Whether this atom derives `Copy`.
    #[serde(default)]
    pub(crate) copy: bool,
    /// Keywords parsed by this atom.
    pub(crate) variants: Vec<AtomVariantSchema>,
}

/// One keyword arm in an [`AtomSchema`].
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AtomVariantSchema {
    /// Keyword matched on the token stream.
    pub(crate) keyword: String,
    /// Variant name when `shape = "enum"`.
    pub(crate) variant: Option<String>,
    /// Payload type when `shape = "enum"`.
    pub(crate) payload: Option<String>,
    /// Parse code run after the keyword (`shape = "enum"`).
    pub(crate) parse: Option<String>,
    /// Value code run after the keyword (`shape = "wrapper"`).
    pub(crate) expr: Option<String>,
    /// Whether `parse` returns `(value, span)`.
    #[serde(default)]
    pub(crate) returns_span: bool,
}

/// One `#[bok(...)]` grammar enum.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct GrammarDefSchema {
    /// Rust enum name.
    pub(crate) name: String,
    /// Doc comment for this enum.
    pub(crate) doc: String,
    /// Target module for this grammar.
    pub(crate) module: GrammarModule,
    /// Feature alias from `[cfgs]` that gates this grammar.
    pub(crate) cfg: String,
    /// Narrower owner feature alias; emits a stub when off.
    pub(crate) owner: Option<String>,
    /// Target label shown in unknown-option errors.
    pub(crate) target: String,
    /// Scoped sub-grammars like `with(...)` or `getter(...)`.
    #[serde(default)]
    pub(crate) scopes: Vec<ScopeEntrySchema>,
    /// Shared atoms used in this grammar.
    #[serde(default)]
    pub(crate) atoms: Vec<AtomRefSchema>,
    /// Local keywords not backed by an atom.
    #[serde(default)]
    pub(crate) extras: Vec<ExtraEntrySchema>,
    /// Outer scopes rejected inside this scope.
    #[serde(default)]
    pub(crate) reject_nested_scopes: Vec<String>,
    /// Reject bare `prefix`/`no_prefix` in builder scopes.
    #[serde(default)]
    pub(crate) reject_ambiguous_builder_affix: bool,
    /// Struct-only keywords rejected on `#[bok::builder]` functions.
    #[serde(default)]
    pub(crate) reject_struct_only: Vec<String>,
    /// Keywords rejected at top level with a help hint.
    #[serde(default)]
    pub(crate) reject_unscoped: Vec<UnscopedOptionSchema>,
}

/// Scoped derive block like `getter(...)` or bare `#[bok(getter)]`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ScopeEntrySchema {
    /// Scope keyword (`with`, `getter`, `builder`, `defaults`, `partial`).
    pub(crate) keyword: String,
    /// Variant name on the outer enum.
    pub(crate) variant: String,
    /// Inner enum parsed inside `(...)`.
    pub(crate) inner: String,
    /// Feature alias that owns this scope.
    pub(crate) owner: String,
    /// Allow bare `#[bok(<scope>)]` without parens for field opt-in.
    #[serde(default)]
    pub(crate) allow_bare: bool,
}

/// Reference to an [`AtomSchema`] inside a grammar.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct AtomRefSchema {
    /// Variant name on the outer enum.
    pub(crate) variant: String,
    /// Atom name in `[[atoms]]`.
    pub(crate) atom: String,
}

/// Local keyword arm not backed by a shared atom.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExtraEntrySchema {
    /// Keyword matched on the token stream.
    pub(crate) keyword: String,
    /// Variant name on the outer enum.
    pub(crate) variant: String,
    /// Optional Rust payload type for the variant.
    pub(crate) payload: Option<String>,
    /// Optional parse code run after the keyword.
    pub(crate) parse: Option<String>,
    /// Omit the trailing `Span` field on this variant.
    #[serde(default)]
    pub(crate) no_span: bool,
    /// Whether `parse` returns `(value, span)`.
    #[serde(default)]
    pub(crate) returns_span: bool,
    /// Box the payload in this variant.
    #[serde(default)]
    pub(crate) boxed: bool,
    /// Optional narrower feature alias for this arm.
    pub(crate) owner: Option<String>,
}

/// Rule that rejects unscoped top-level keywords with a help hint.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct UnscopedOptionSchema {
    /// Unscoped keywords rejected at top level.
    pub(crate) keywords: Vec<String>,
    /// Scoped hint shown in the compiler error.
    pub(crate) help: String,
}
