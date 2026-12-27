//! Declarative defaults tables loaded from `src/assets/defaults.toml`.

mod load;
mod parser;
#[cfg(test)]
mod tests;

#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use self::load::load_leaves;
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
use self::load::string_list;
#[cfg(any(feature = "with", feature = "builder"))]
use self::load::{load_append_methods, load_containers};
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
use self::load::{load_duration_specs, load_format_aliases};
use self::load::{load_naming, load_options};
use self::parser::parse_static_toml;
use crate::assets::DEFAULTS_TOML;

/// Syntactic category of a non-generic leaf type name.
#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LeafClass {
    /// Rust `bool` primitive.
    Bool,
    /// Built-in `Copy` primitive or std value type.
    CopyPrim,
    /// Owned `String`.
    OwnedString,
    /// Owned `PathBuf`.
    OwnedPath,
}

/// Syntactic category of a generic collection container.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ContainerArity {
    Sequence,
    Map,
}

/// Method that adds one item to a collection.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AppendMethod {
    Push,
    PushBack,
    InsertSet,
    InsertMap,
}

/// Declarative duration unit entry loaded from `[durations].specs`.
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DurationSpec {
    pub(crate) suffix: String,
    pub(crate) ctor: String,
    pub(crate) scale: u64,
}

/// Option vocabulary table read from `[options]` in `defaults.toml`.
#[derive(Default)]
pub(crate) struct OptionTables {
    #[cfg(any(
        feature = "with",
        feature = "getters",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    pub(crate) struct_opts: Vec<String>,
    #[cfg(any(
        feature = "with",
        feature = "getters",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    pub(super) struct_opt_set: BTreeSet<String>,
    #[cfg(any(
        feature = "with",
        feature = "getters",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    pub(crate) field_opts: Vec<String>,
    #[cfg(any(
        feature = "with",
        feature = "getters",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    pub(super) field_opt_set: BTreeSet<String>,
    #[cfg(feature = "enum-str")]
    pub(crate) enum_opts: Vec<String>,
    #[cfg(feature = "enum-str")]
    pub(crate) variant_opts: Vec<String>,
    #[cfg(feature = "builder")]
    pub(crate) fn_builder_opts: Vec<String>,
    #[cfg(feature = "enum-str")]
    pub(crate) case_styles: Vec<String>,
}

/// Default naming conventions read from `[naming]` in `defaults.toml`.
#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
#[derive(Default)]
pub(crate) struct NamingDefaults {
    #[cfg(any(
        feature = "builder",
        feature = "enum-str",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    pub(crate) crate_path: String,
    #[cfg(feature = "with")]
    pub(crate) with_prefix: String,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) clear_prefix: String,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) maybe_prefix: String,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) bool_setter_prefix: String,
    #[cfg(feature = "builder")]
    pub(crate) builder_getter_prefix: String,
    #[cfg(feature = "getters")]
    pub(crate) getters_prefix: String,
    #[cfg(feature = "getters")]
    pub(crate) mut_suffix: String,
    #[cfg(feature = "builder")]
    pub(crate) builder_prefix: String,
    #[cfg(feature = "builder")]
    pub(crate) builder_suffix: String,
    #[cfg(feature = "builder")]
    pub(crate) state_mod_suffix: String,
    #[cfg(feature = "builder")]
    pub(crate) state_param: String,
    #[cfg(feature = "builder")]
    pub(crate) field_storage_prefix: String,
    #[cfg(feature = "builder")]
    pub(crate) call_fn_prefix: String,
    #[cfg(feature = "builder")]
    pub(crate) start_fn: String,
    #[cfg(feature = "builder")]
    pub(crate) finish_fn: String,
    #[cfg(feature = "builder")]
    pub(crate) fn_finish_fn: String,
    #[cfg(feature = "builder")]
    pub(crate) to_builder_fn: String,
    #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
    pub(crate) defaults_const: String,
    #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
    pub(crate) defaults_fn: String,
}

/// Parsed declarative defaults loaded once from `src/assets/defaults.toml`.
#[derive(Default)]
pub(crate) struct MacroDefaults {
    #[cfg(any(
        feature = "with",
        feature = "getters",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    leaves: BTreeMap<String, LeafClass>,
    #[cfg(any(feature = "with", feature = "builder"))]
    containers: BTreeMap<String, ContainerArity>,
    #[cfg(any(feature = "with", feature = "builder"))]
    append_methods: BTreeMap<String, AppendMethod>,
    #[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
    reserved_bare: BTreeSet<String>,
    #[cfg(feature = "builder")]
    reserved_builder_fields: BTreeSet<String>,
    pub(crate) naming: NamingDefaults,
    pub(crate) options: OptionTables,
    #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
    format_aliases: BTreeMap<String, String>,
    #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
    duration_specs: Vec<DurationSpec>,
}

impl MacroDefaults {
    /// Returns the shared declarative defaults table, parsed once per process.
    pub(crate) fn get() -> &'static Self {
        static TABLE: LazyLock<MacroDefaults> = LazyLock::new(MacroDefaults::load);
        &TABLE
    }

    #[cfg(any(
        feature = "with",
        feature = "getters",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    pub(crate) fn leaf_class(&self, name: &str) -> Option<LeafClass> {
        self.leaves.get(name).copied()
    }

    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) fn container_arity(&self, name: &str) -> Option<ContainerArity> {
        self.containers.get(name).copied()
    }

    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) fn append_method(&self, name: &str) -> Option<AppendMethod> {
        self.append_methods.get(name).copied()
    }

    #[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
    pub(crate) fn is_reserved_bare(&self, name: &str) -> bool {
        self.reserved_bare.contains(name)
    }

    #[cfg(feature = "builder")]
    pub(crate) fn is_reserved_builder_field(&self, name: &str) -> bool {
        self.reserved_builder_fields.contains(name)
    }

    #[cfg(any(
        feature = "with",
        feature = "getters",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    pub(crate) fn is_known_struct_opt(&self, name: &str) -> bool {
        self.options.struct_opt_set.contains(name)
    }

    #[cfg(any(
        feature = "with",
        feature = "getters",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    pub(crate) fn is_known_field_opt(&self, name: &str) -> bool {
        self.options.field_opt_set.contains(name)
    }

    #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
    pub(crate) fn format_canonical(&self, token: &str) -> Option<&str> {
        self.format_aliases.get(token).map(String::as_str)
    }

    #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
    pub(crate) fn duration_specs(&self) -> &[DurationSpec] {
        &self.duration_specs
    }

    fn load() -> Self {
        let Some(doc) = parse_static_toml(DEFAULTS_TOML) else {
            return Self::default();
        };

        Self {
            #[cfg(any(
                feature = "with",
                feature = "getters",
                feature = "builder",
                feature = "defaults-toml",
                feature = "defaults-yaml"
            ))]
            leaves: load_leaves(&doc),
            #[cfg(any(feature = "with", feature = "builder"))]
            containers: load_containers(&doc),
            #[cfg(any(feature = "with", feature = "builder"))]
            append_methods: load_append_methods(&doc),
            #[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
            reserved_bare: string_list(&doc, "identifiers", "reserved_bare")
                .into_iter()
                .collect(),
            #[cfg(feature = "builder")]
            reserved_builder_fields: string_list(&doc, "identifiers", "reserved_builder_fields")
                .into_iter()
                .collect(),
            naming: load_naming(&doc),
            options: load_options(&doc),
            #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
            format_aliases: load_format_aliases(&doc),
            #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
            duration_specs: load_duration_specs(&doc),
        }
    }
}
