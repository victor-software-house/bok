//! Rust types for `codegen/schema/defaults.toml`.

use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::Deserialize;

use crate::error::CodegenError;

/// Root table for `codegen/schema/defaults.toml`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DefaultsSchema {
    /// Non-generic leaf types for smart setters and getters.
    pub(crate) leaves: LeavesSchema,
    /// Known std and common collection types.
    pub(crate) containers: ContainersSchema,
    /// Reserved bare method names and internal builder field names.
    pub(crate) identifiers: IdentifiersSchema,
    /// Default prefixes, suffixes, and names across derives.
    pub(crate) naming: NamingSchema,
    /// Case styles for `EnumStr` `rename_all`.
    pub(crate) case_styles: Vec<CaseStyleEntry>,
    /// File extensions and format aliases for `Defaults`.
    pub(crate) formats: FormatsSchema,
    /// Duration units parsed by `Defaults`.
    pub(crate) durations: Vec<DurationEntry>,
}

impl DefaultsSchema {
    /// Checks each list in `defaults.toml` for duplicate entries.
    pub(crate) fn validate(&self) -> Result<(), CodegenError> {
        check_unique(
            self.leaves
                .bool
                .iter()
                .chain(&self.leaves.copy)
                .chain(&self.leaves.owned_string)
                .chain(&self.leaves.owned_path),
            "leaf type",
        )?;
        check_unique(
            self.containers.sequence.iter().chain(&self.containers.map),
            "container",
        )?;
        check_unique(
            self.containers
                .push_seq
                .iter()
                .chain(&self.containers.push_back_seq)
                .chain(&self.containers.insert_seq)
                .chain(&self.containers.map),
            "append container",
        )?;
        check_unique(
            self.case_styles.iter().map(|style| &style.name),
            "case style",
        )
    }
}

/// Leaf type groups.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct LeavesSchema {
    /// Boolean types.
    pub(crate) bool: Vec<String>,
    /// Built-in `Copy` types returned by value from `Getter`.
    pub(crate) copy: Vec<String>,
    /// Owned string types that take `impl Into<T>` and return `&str`.
    pub(crate) owned_string: Vec<String>,
    /// Owned path types that take `impl Into<T>` and return `&Path`.
    pub(crate) owned_path: Vec<String>,
}

/// Known generic containers and how elements append.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct ContainersSchema {
    /// Single-item sequence and set types.
    pub(crate) sequence: Vec<String>,
    /// Types extended via `.push(value)`.
    pub(crate) push_seq: Vec<String>,
    /// Types extended via `.push_back(value)`.
    pub(crate) push_back_seq: Vec<String>,
    /// Sets extended via `.insert(value)`.
    pub(crate) insert_seq: Vec<String>,
    /// Maps extended via `.insert(key, value)`.
    pub(crate) map: Vec<String>,
}

/// Reserved names rejected as bare stems or builder fields.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct IdentifiersSchema {
    /// Bare stems blocked without a prefix or suffix (`self`, `Self`, etc.).
    pub(crate) reserved_bare: Vec<String>,
    /// Field names kept for internal typestate builder slots.
    pub(crate) reserved_builder_fields: Vec<String>,
}

/// Default names shared across derives.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct NamingSchema {
    /// Default path to `bok`.
    pub(crate) crate_path: String,
    /// Default prefix for `#[derive(With)]`.
    pub(crate) with_prefix: String,
    /// Prefix for flag and option clear methods (`without_*`).
    pub(crate) clear_prefix: String,
    /// Prefix for `Option` passthrough setters (`maybe_*`).
    pub(crate) maybe_prefix: String,
    /// Default getter prefix inside `#[derive(Builder)]`.
    pub(crate) builder_getter_prefix: String,
    /// Default prefix for `#[derive(Getter)]`.
    pub(crate) getter_prefix: String,
    /// Suffix for mutable readers (`*_mut`).
    pub(crate) mut_suffix: String,
    /// Default setter prefix for `#[derive(Builder)]`.
    pub(crate) builder_prefix: String,
    /// Suffix for generated builder structs (`*Builder`).
    pub(crate) builder_suffix: String,
    /// Suffix for generated typestate modules (`*_builder`).
    pub(crate) state_mod_suffix: String,
    /// Name of the synthetic generic parameter for builder typestate.
    pub(crate) state_param: String,
    /// Prefix for internal storage fields on generated builder structs.
    pub(crate) field_storage_prefix: String,
    /// Prefix for internal bridge methods on `#[bok::builder]` impl blocks.
    pub(crate) call_fn_prefix: String,
    /// Default entrypoint name for builders (`builder`).
    pub(crate) start_fn: String,
    /// Default finalizer name for struct builders (`build`).
    pub(crate) finish_fn: String,
    /// Default finalizer name for function builders (`call`).
    pub(crate) fn_finish_fn: String,
    /// Default name for `to_builder`.
    pub(crate) to_builder_fn: String,
    /// Default `const` name for single-preset `#[derive(Defaults)]`.
    pub(crate) defaults_const: String,
    /// Default fn name for single-preset `#[derive(Defaults)]`.
    pub(crate) defaults_fn: String,
    /// Default prefix for `#[derive(Partial)]` structs.
    pub(crate) partial_prefix: String,
}

/// One `rename_all` case entry.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct CaseStyleEntry {
    /// Rust `CaseRule` variant name.
    pub(crate) variant: String,
    /// String value accepted by `rename_all = "..."`.
    pub(crate) name: String,
}

/// Extensions and format names for `Defaults`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FormatsSchema {
    /// Extensions and names for TOML.
    pub(crate) toml: Vec<String>,
    /// Extensions and names for YAML (and JSON).
    pub(crate) yaml: Vec<String>,
}

/// One duration unit rule for `core::time::Duration`.
#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct DurationEntry {
    /// Unit text (`ns`, `us`, `ms`, `s`, `m`, `h`).
    pub(crate) suffix: String,
    /// `Duration` constructor (`from_secs`, `from_millis`, etc.).
    pub(crate) ctor: String,
    /// Scale factor passed to `ctor`.
    pub(crate) scale: u64,
}

fn check_unique<'a>(
    items: impl IntoIterator<Item = &'a String>,
    category: &'static str,
) -> Result<(), CodegenError> {
    let mut seen = BTreeSet::new();
    for name in items {
        if !seen.insert(name.as_str()) {
            return Err(CodegenError::DuplicateEntry {
                category,
                name: name.clone(),
                context: String::from("defaults.toml"),
            });
        }
    }
    Ok(())
}
