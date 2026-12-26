//! Declarative defaults tables loaded from `src/assets/defaults.toml`.

#[cfg(test)]
mod tests;

#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use std::collections::BTreeMap;
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
use std::collections::BTreeSet;
use std::sync::LazyLock;

#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
use toml_edit::Value;
use toml_edit::{Document, Item};

use crate::assets::DEFAULTS_TOML;

/// Syntactic category of a non-generic leaf type name.
#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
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
    pub(crate) field_opts: Vec<String>,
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
    #[cfg(any(feature = "builder", feature = "enum-str"))]
    pub(crate) crate_path: String,
    #[cfg(feature = "with")]
    pub(crate) with_prefix: String,
    #[cfg(feature = "getters")]
    pub(crate) getters_prefix: String,
    #[cfg(feature = "builder")]
    pub(crate) builder_prefix: String,
    #[cfg(feature = "builder")]
    pub(crate) builder_suffix: String,
    #[cfg(feature = "builder")]
    pub(crate) state_mod_suffix: String,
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
    #[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
    leaves: BTreeMap<String, LeafClass>,
    #[cfg(any(feature = "with", feature = "builder"))]
    containers: BTreeMap<String, ContainerArity>,
    #[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
    reserved_bare: BTreeSet<String>,
    pub(crate) naming: NamingDefaults,
    pub(crate) options: OptionTables,
    #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
    format_aliases: BTreeMap<String, String>,
    #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
    duration_units: Vec<String>,
}

impl MacroDefaults {
    /// Returns the shared declarative defaults table, parsed once per process.
    pub(crate) fn get() -> &'static Self {
        static TABLE: LazyLock<MacroDefaults> = LazyLock::new(MacroDefaults::load);
        &TABLE
    }

    #[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
    pub(crate) fn leaf_class(&self, name: &str) -> Option<LeafClass> {
        self.leaves.get(name).copied()
    }

    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) fn container_arity(&self, name: &str) -> Option<ContainerArity> {
        self.containers.get(name).copied()
    }

    #[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
    pub(crate) fn is_reserved_bare(&self, name: &str) -> bool {
        self.reserved_bare.contains(name)
    }

    #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
    pub(crate) fn format_canonical(&self, token: &str) -> Option<&str> {
        self.format_aliases.get(token).map(String::as_str)
    }

    #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
    pub(crate) fn duration_units(&self) -> &[String] {
        &self.duration_units
    }

    fn load() -> Self {
        let Ok(doc) = Document::parse(DEFAULTS_TOML) else {
            return Self::default();
        };

        #[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
        let leaves = load_leaves(&doc);
        #[cfg(any(feature = "with", feature = "builder"))]
        let containers = load_containers(&doc);
        #[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
        let reserved_bare = string_list(&doc, "identifiers", "reserved_bare")
            .into_iter()
            .collect();

        let naming = NamingDefaults {
            #[cfg(any(feature = "builder", feature = "enum-str"))]
            crate_path: string_entry(&doc, "naming", "crate_path"),
            #[cfg(feature = "with")]
            with_prefix: string_entry(&doc, "naming", "with_prefix"),
            #[cfg(feature = "getters")]
            getters_prefix: string_entry(&doc, "naming", "getters_prefix"),
            #[cfg(feature = "builder")]
            builder_prefix: string_entry(&doc, "naming", "builder_prefix"),
            #[cfg(feature = "builder")]
            builder_suffix: string_entry(&doc, "naming", "builder_suffix"),
            #[cfg(feature = "builder")]
            state_mod_suffix: string_entry(&doc, "naming", "state_mod_suffix"),
            #[cfg(feature = "builder")]
            start_fn: string_entry(&doc, "naming", "start_fn"),
            #[cfg(feature = "builder")]
            finish_fn: string_entry(&doc, "naming", "finish_fn"),
            #[cfg(feature = "builder")]
            fn_finish_fn: string_entry(&doc, "naming", "fn_finish_fn"),
            #[cfg(feature = "builder")]
            to_builder_fn: string_entry(&doc, "naming", "to_builder_fn"),
            #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
            defaults_const: string_entry(&doc, "naming", "defaults_const"),
            #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
            defaults_fn: string_entry(&doc, "naming", "defaults_fn"),
        };

        let options = OptionTables {
            #[cfg(any(
                feature = "with",
                feature = "getters",
                feature = "builder",
                feature = "defaults-toml",
                feature = "defaults-yaml"
            ))]
            struct_opts: string_list(&doc, "options", "struct"),
            #[cfg(any(
                feature = "with",
                feature = "getters",
                feature = "builder",
                feature = "defaults-toml",
                feature = "defaults-yaml"
            ))]
            field_opts: string_list(&doc, "options", "field"),
            #[cfg(feature = "enum-str")]
            enum_opts: string_list(&doc, "options", "enum"),
            #[cfg(feature = "enum-str")]
            variant_opts: string_list(&doc, "options", "variant"),
            #[cfg(feature = "builder")]
            fn_builder_opts: string_list(&doc, "options", "fn_builder"),
            #[cfg(feature = "enum-str")]
            case_styles: string_list(&doc, "options", "case_styles"),
        };

        #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
        let format_aliases = load_format_aliases(&doc);
        #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
        let duration_units = string_list(&doc, "durations", "units");

        Self {
            #[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
            leaves,
            #[cfg(any(feature = "with", feature = "builder"))]
            containers,
            #[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
            reserved_bare,
            naming,
            options,
            #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
            format_aliases,
            #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
            duration_units,
        }
    }
}

#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
fn load_leaves(doc: &Document<&'static str>) -> BTreeMap<String, LeafClass> {
    let mut leaves = BTreeMap::new();
    for (key, class) in [
        ("bool", LeafClass::Bool),
        ("copy", LeafClass::CopyPrim),
        ("owned_string", LeafClass::OwnedString),
        ("owned_path", LeafClass::OwnedPath),
    ] {
        for name in string_list(doc, "leaves", key) {
            leaves.insert(name, class);
        }
    }
    leaves
}

#[cfg(any(feature = "with", feature = "builder"))]
fn load_containers(doc: &Document<&'static str>) -> BTreeMap<String, ContainerArity> {
    let mut containers = BTreeMap::new();
    for (key, arity) in [
        ("sequence", ContainerArity::Sequence),
        ("map", ContainerArity::Map),
    ] {
        for name in string_list(doc, "containers", key) {
            containers.insert(name, arity);
        }
    }
    containers
}

#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
fn load_format_aliases(doc: &Document<&'static str>) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Some(table) = doc.get("formats").and_then(Item::as_table_like) else {
        return map;
    };
    for (canonical, item) in table.iter() {
        if let Some(array) = item.as_array() {
            for alias in array.iter().filter_map(Value::as_str) {
                map.insert(alias.to_owned(), canonical.to_owned());
            }
        }
    }
    map
}

fn string_entry(doc: &Document<&'static str>, section: &str, key: &str) -> String {
    doc.get(section)
        .and_then(Item::as_table_like)
        .and_then(|table| table.get(key))
        .and_then(Item::as_str)
        .map_or_default(str::to_owned)
}

fn string_list(doc: &Document<&'static str>, section: &str, key: &str) -> Vec<String> {
    let Some(table) = doc.get(section).and_then(Item::as_table_like) else {
        return Vec::new();
    };
    let Some(array) = table.get(key).and_then(Item::as_array) else {
        return Vec::new();
    };
    array
        .iter()
        .filter_map(|entry| entry.as_str().map(str::to_owned))
        .collect()
}
