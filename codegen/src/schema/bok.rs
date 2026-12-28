//! Typed schema model for user-facing `bok.toml` and `[package.metadata.bok]`.
//!
//! `schemars` derives `schemas/bok.schema.json` directly from these types, and
//! `tests.rs` proves every key, section, enum variant, and case style stays in
//! lockstep with `codegen/schema/config.toml` and
//! `codegen/schema/defaults.toml`.

#[cfg(test)]
mod tests;

use schemars::JsonSchema;
use serde::Deserialize;

/// Input conversion policy for `with` and `builder` setters.
#[derive(Clone, Copy, Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum IntoChoice {
    /// Accept `impl Into<T>` for `String` and `PathBuf`; exact types otherwise.
    Smart,
    /// Accept `impl Into<T>` for every field.
    Into,
    /// Require the exact field type without `impl Into<T>`.
    Exact,
}

/// Boolean field setter policy for `with` and `builder`.
#[derive(Clone, Copy, Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BoolChoice {
    /// Emit zero-argument `<flag>()` and `without_<flag>()` toggles.
    Flag,
    /// Emit a single `<flag>(bool)` setter.
    Param,
}

/// Return view policy for `#[derive(bok::Getter)]`.
#[derive(Clone, Copy, Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum GetterReturnChoice {
    /// Return `Copy` types by value and borrowed views (`&str`, `&Path`,
    /// `&[T]`) for owned types.
    Smart,
    /// Return fields by value (`Copy`).
    Copy,
    /// Return exact shared references (`&T`).
    Ref,
    /// Return `&<T as Deref>::Target`.
    Deref,
}

/// Case conversion rule for `#[derive(bok::EnumStr)]` `rename_all`.
#[derive(Clone, Copy, Debug, Deserialize, JsonSchema)]
pub(crate) enum CaseStyleChoice {
    /// `kebab-case`.
    #[serde(rename = "kebab-case")]
    Kebab,
    /// `snake_case`.
    #[serde(rename = "snake_case")]
    Snake,
    /// `SCREAMING_SNAKE_CASE`.
    #[serde(rename = "SCREAMING_SNAKE_CASE")]
    ScreamingSnake,
    /// `SCREAMING-KEBAB-CASE`.
    #[serde(rename = "SCREAMING-KEBAB-CASE")]
    ScreamingKebab,
    /// `camelCase`.
    #[serde(rename = "camelCase")]
    Camel,
    /// `PascalCase`.
    #[serde(rename = "PascalCase")]
    Pascal,
    /// `lowercase`.
    #[serde(rename = "lowercase")]
    Lower,
    /// `UPPERCASE`.
    #[serde(rename = "UPPERCASE")]
    Upper,
}

/// Crate-level `[package.metadata.bok]` or external `bok.toml` configuration.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "bok crate configuration")]
#[expect(
    dead_code,
    reason = "fields define the serde and JSON Schema contract for user bok.toml files"
)]
pub(crate) struct BokConfig {
    /// Relative path to an external `bok.toml` file (valid only inside
    /// `[package.metadata.bok]`).
    pub(crate) config: Option<String>,
    /// Default input conversion policy cascaded to `[with]` and `[builder]`.
    pub(crate) into: Option<IntoChoice>,
    /// Default boolean setter policy cascaded to `[with]` and `[builder]`.
    pub(crate) bool: Option<BoolChoice>,
    /// Default `const` emission cascaded to `[with]`, `[builder]`, and
    /// `[defaults]`.
    #[serde(rename = "const")]
    pub(crate) const_mode: Option<bool>,
    /// Custom Rust path to the `bok` runtime crate (default `"::bok"`).
    #[serde(rename = "crate")]
    pub(crate) crate_path: Option<String>,
    /// Additional `Copy` type identifiers returned by value in `Getter` and
    /// `Builder` getters.
    #[serde(rename = "copy_types")]
    pub(crate) copy_idents: Option<Vec<String>>,
    /// Defaults for `#[derive(bok::With)]`.
    pub(crate) with: Option<WithSection>,
    /// Defaults for `#[derive(bok::Builder)]` and `#[bok::builder]`.
    pub(crate) builder: Option<BuilderSection>,
    /// Defaults for `#[derive(bok::Getter)]`.
    pub(crate) getter: Option<GetterSection>,
    /// Defaults for `#[derive(bok::Defaults)]`.
    pub(crate) defaults: Option<DefaultsSection>,
    /// Defaults for `#[derive(bok::EnumStr)]`.
    pub(crate) enum_str: Option<EnumStrSection>,
    /// Defaults for `#[derive(bok::Partial)]`.
    pub(crate) partial: Option<PartialSection>,
}

/// Crate-level defaults for `#[derive(bok::With)]`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[expect(
    dead_code,
    reason = "fields define the serde and JSON Schema contract for `[with]`"
)]
pub(crate) struct WithSection {
    /// Custom method prefix (default `"with_"`).
    pub(crate) prefix: Option<String>,
    /// Omit the method prefix when `true`.
    pub(crate) no_prefix: Option<bool>,
    /// Default input conversion policy for `With`.
    pub(crate) into: Option<IntoChoice>,
    /// Default boolean setter policy for `With`.
    pub(crate) bool: Option<BoolChoice>,
    /// Emit `const fn` setters by default when `true`.
    #[serde(rename = "const")]
    pub(crate) const_mode: Option<bool>,
    /// Default composite fields to closure setters (`FnOnce(T) -> T`) when
    /// `true`.
    pub(crate) nested: Option<bool>,
}

/// Crate-level defaults for `#[derive(bok::Builder)]` and `#[bok::builder]`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[expect(
    dead_code,
    reason = "fields define the serde and JSON Schema contract for `[builder]`"
)]
pub(crate) struct BuilderSection {
    /// Custom setter prefix (default `""`).
    pub(crate) setter_prefix: Option<String>,
    /// Omit the setter prefix when `true`.
    pub(crate) no_setter_prefix: Option<bool>,
    /// Custom builder-side getter prefix (default `"get_"`).
    pub(crate) getter_prefix: Option<String>,
    /// Omit the builder-side getter prefix when `true`.
    pub(crate) no_getter_prefix: Option<bool>,
    /// Default input conversion policy for builders.
    pub(crate) into: Option<IntoChoice>,
    /// Default boolean setter policy for builders.
    pub(crate) bool: Option<BoolChoice>,
    /// Emit `const` builders by default when `true`.
    #[serde(rename = "const")]
    pub(crate) const_mode: Option<bool>,
    /// Allow repeated field assignment on builders when `true`.
    pub(crate) overwritable: Option<bool>,
    /// Emit builder-side getters for every field by default when `true`.
    pub(crate) getter: Option<bool>,
    /// Emit `.to_builder()` on struct builders when `true` (default `true`).
    pub(crate) to_builder: Option<bool>,
    /// Emit `impl Default` on struct builders when `true`.
    pub(crate) default: Option<bool>,
}

/// Crate-level defaults for `#[derive(bok::Getter)]`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[expect(
    dead_code,
    reason = "fields define the serde and JSON Schema contract for `[getter]`"
)]
pub(crate) struct GetterSection {
    /// Custom reader prefix (default `""`).
    pub(crate) prefix: Option<String>,
    /// Omit the reader prefix when `true`.
    pub(crate) no_prefix: Option<bool>,
    /// Custom reader suffix (default `""`).
    pub(crate) suffix: Option<String>,
    /// Omit the reader suffix when `true`.
    pub(crate) no_suffix: Option<bool>,
    /// Default return view policy (`smart`, `copy`, `ref`, `deref`).
    #[serde(rename = "return")]
    pub(crate) return_mode: Option<GetterReturnChoice>,
    /// Also emit `<field>_mut(&mut self)` readers when `true`.
    #[serde(rename = "mut")]
    pub(crate) mut_policy: Option<bool>,
}

/// Crate-level defaults for `#[derive(bok::Defaults)]`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[expect(
    dead_code,
    reason = "fields define the serde and JSON Schema contract for `[defaults]`"
)]
pub(crate) struct DefaultsSection {
    /// Emit `const` defaults by default when `true`.
    #[serde(rename = "const")]
    pub(crate) const_mode: Option<bool>,
    /// Emit `impl Default` in single-preset mode when `true` (default `true`).
    pub(crate) default: Option<bool>,
    /// Permit unreferenced keys in TOML/YAML files when `true` (default
    /// `false`).
    pub(crate) allow_unknown: Option<bool>,
}

/// Crate-level defaults for `#[derive(bok::EnumStr)]`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[expect(
    dead_code,
    reason = "fields define the serde and JSON Schema contract for `[enum_str]`"
)]
pub(crate) struct EnumStrSection {
    /// Default variant naming convention (`kebab-case`, `snake_case`, etc.).
    pub(crate) rename_all: Option<CaseStyleChoice>,
    /// Match variant strings ASCII case-insensitively when `true`.
    pub(crate) case_insensitive: Option<bool>,
    /// Trim ASCII whitespace before matching when `true`.
    pub(crate) trim: Option<bool>,
    /// Take `self` by value in `as_str(self)` when `true` (default `true`).
    pub(crate) copy: Option<bool>,
    /// Emit `Display` when `true` (default `true`).
    pub(crate) display: Option<bool>,
    /// Emit `FromStr` when `true` (default `true`).
    pub(crate) from_str: Option<bool>,
    /// Emit both `serde::Serialize` and `serde::Deserialize` when `true`
    /// (default `false`).
    pub(crate) serde: Option<bool>,
    /// Emit `serde::Serialize` when `true` (default `false`).
    pub(crate) serialize: Option<bool>,
    /// Emit `serde::Deserialize` when `true` (default `false`).
    pub(crate) deserialize: Option<bool>,
    /// Custom Rust path to the `serde` crate (default `"::serde"`).
    pub(crate) serde_crate: Option<String>,
}

/// Crate-level defaults for `#[derive(bok::Partial)]`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[expect(
    dead_code,
    reason = "fields define the serde and JSON Schema contract for `[partial]`"
)]
pub(crate) struct PartialSection {
    /// Companion struct prefix (default `"Partial"`).
    pub(crate) prefix: Option<String>,
    /// Omit the companion struct prefix when `true`.
    pub(crate) no_prefix: Option<bool>,
    /// Companion struct suffix (default `""`).
    pub(crate) suffix: Option<String>,
    /// Omit the companion struct suffix when `true`.
    pub(crate) no_suffix: Option<bool>,
    /// Emit `impl Default` on the companion struct when `true` (default
    /// `true`).
    pub(crate) default: Option<bool>,
    /// Wrap `Option<T>` fields as `Option<Option<T>>` when `true`.
    pub(crate) wrap_option: Option<bool>,
    /// Default trait paths derived on every companion partial struct.
    pub(crate) derives: Option<Vec<String>>,
}
