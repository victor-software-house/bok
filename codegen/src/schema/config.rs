//! Typed schema model for `codegen/schema/config.toml`.

use schemars::JsonSchema;
use serde::Deserialize;

/// Parsing strategy for one key or affix pair inside a
/// `[package.metadata.bok.*]` section.
#[derive(Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FieldParser {
    /// Pair of `prefix = "..."` and `no_prefix = true` validated as Rust
    /// identifier prefixes.
    PrefixPair,
    /// Pair of `suffix = "..."` and `no_suffix = true` validated as Rust
    /// identifier suffixes.
    SuffixPair,
    /// Closed string enum referencing an entry in `[[enums]]`.
    EnumStr,
    /// Boolean flag selecting between two Rust enum variants (`on` / `off`).
    Toggle,
    /// Case convention name validated against `defaults.toml`
    /// `[[case_styles]]`.
    CaseStyle,
    /// Single Rust path string validated with `syn::Path`.
    RustPath,
    /// List of Rust trait paths (for example `derives = ["Clone", "Debug"]`).
    PathArray,
}

/// Root schema for `codegen/schema/config.toml`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ConfigSchema {
    /// Closed string enums shared across root and section config keys.
    pub(crate) enums: Vec<EnumParserSchema>,
    /// Root-level keys allowed directly under `[package.metadata.bok]` or
    /// `bok.toml`.
    pub(crate) root: RootSchema,
    /// Per-derive configuration sections (`[with]`, `[builder]`, `[getter]`,
    /// etc.).
    pub(crate) sections: Vec<SectionSchema>,
}

/// Closed string enum decoder definition.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct EnumParserSchema {
    /// Logical enum name referenced by `enum_ref`.
    pub(crate) name: String,
    /// Generated Rust parser function name.
    pub(crate) fn_name: String,
    /// Target Rust policy enum type.
    pub(crate) target: String,
    /// Allowed TOML string keys and their Rust enum variants.
    pub(crate) choices: Vec<EnumChoiceSchema>,
}

/// One string-to-variant mapping inside [`EnumParserSchema`].
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct EnumChoiceSchema {
    /// TOML string value.
    pub(crate) key: String,
    /// Rust enum variant identifier.
    pub(crate) variant: String,
}

/// Root-level key inventory for `[package.metadata.bok]` and `bok.toml`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RootSchema {
    /// Allowed root-level scalar/array keys (section names are added
    /// automatically).
    pub(crate) keys: Vec<String>,
}

/// One per-derive configuration section table.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SectionSchema {
    /// Section table name (`with`, `builder`, `getter`, `defaults`, `enum_str`,
    /// `partial`).
    pub(crate) name: String,
    /// Feature-gate alias from `grammar.toml` `[cfgs]`.
    pub(crate) cfg: String,
    /// Reject bare `prefix`/`no_prefix` with an explicit builder disambiguation
    /// diagnostic.
    #[serde(default)]
    pub(crate) reject_ambiguous_prefix: bool,
    /// Reject combining `serde` with `serialize` or `deserialize` in the same
    /// table.
    #[serde(default)]
    pub(crate) reject_serde_overlap: bool,
    /// Keys allowed inside this section.
    pub(crate) fields: Vec<SectionFieldSchema>,
}

/// One key (or affix pair) inside a [`SectionSchema`].
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SectionFieldSchema {
    /// Primary TOML key name.
    pub(crate) key: String,
    /// Companion boolean opt-out key for affix pairs (`no_prefix`, `no_suffix`,
    /// etc.).
    pub(crate) no_key: Option<String>,
    /// Decoder strategy for this key.
    pub(crate) parser: FieldParser,
    /// Referenced `[[enums]]` name when `parser = "enum_str"`.
    pub(crate) enum_ref: Option<String>,
    /// Rust variant path when `parser = "toggle"` is `true`.
    pub(crate) on: Option<String>,
    /// Rust variant path when `parser = "toggle"` is `false`.
    pub(crate) off: Option<String>,
    /// Target field name on the generated section config struct.
    pub(crate) field: String,
}
