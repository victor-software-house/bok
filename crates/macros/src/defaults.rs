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
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
use toml_edit::Value;
use toml_edit::{Document, Item};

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
    struct_opt_set: BTreeSet<String>,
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
    field_opt_set: BTreeSet<String>,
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
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) clear_prefix: String,
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) maybe_prefix: String,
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
        let Ok(doc) = Document::parse(DEFAULTS_TOML) else {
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

fn load_naming(doc: &Document<&'static str>) -> NamingDefaults {
    NamingDefaults {
        #[cfg(any(feature = "builder", feature = "enum-str"))]
        crate_path: string_entry(doc, "naming", "crate_path"),
        #[cfg(feature = "with")]
        with_prefix: string_entry(doc, "naming", "with_prefix"),
        #[cfg(any(feature = "with", feature = "builder"))]
        clear_prefix: string_entry(doc, "naming", "clear_prefix"),
        #[cfg(any(feature = "with", feature = "builder"))]
        maybe_prefix: string_entry(doc, "naming", "maybe_prefix"),
        #[cfg(feature = "getters")]
        getters_prefix: string_entry(doc, "naming", "getters_prefix"),
        #[cfg(feature = "getters")]
        mut_suffix: string_entry(doc, "naming", "mut_suffix"),
        #[cfg(feature = "builder")]
        builder_prefix: string_entry(doc, "naming", "builder_prefix"),
        #[cfg(feature = "builder")]
        builder_suffix: string_entry(doc, "naming", "builder_suffix"),
        #[cfg(feature = "builder")]
        state_mod_suffix: string_entry(doc, "naming", "state_mod_suffix"),
        #[cfg(feature = "builder")]
        state_param: string_entry(doc, "naming", "state_param"),
        #[cfg(feature = "builder")]
        field_storage_prefix: string_entry(doc, "naming", "field_storage_prefix"),
        #[cfg(feature = "builder")]
        call_fn_prefix: string_entry(doc, "naming", "call_fn_prefix"),
        #[cfg(feature = "builder")]
        start_fn: string_entry(doc, "naming", "start_fn"),
        #[cfg(feature = "builder")]
        finish_fn: string_entry(doc, "naming", "finish_fn"),
        #[cfg(feature = "builder")]
        fn_finish_fn: string_entry(doc, "naming", "fn_finish_fn"),
        #[cfg(feature = "builder")]
        to_builder_fn: string_entry(doc, "naming", "to_builder_fn"),
        #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
        defaults_const: string_entry(doc, "naming", "defaults_const"),
        #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
        defaults_fn: string_entry(doc, "naming", "defaults_fn"),
    }
}

fn load_options(doc: &Document<&'static str>) -> OptionTables {
    #[cfg(any(
        feature = "with",
        feature = "getters",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    let struct_opts = string_list(doc, "options", "struct");
    #[cfg(any(
        feature = "with",
        feature = "getters",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    let struct_opt_set = struct_opts.iter().cloned().collect();
    #[cfg(any(
        feature = "with",
        feature = "getters",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    let field_opts = string_list(doc, "options", "field");
    #[cfg(any(
        feature = "with",
        feature = "getters",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    let field_opt_set = field_opts.iter().cloned().collect();

    OptionTables {
        #[cfg(any(
            feature = "with",
            feature = "getters",
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml"
        ))]
        struct_opts,
        #[cfg(any(
            feature = "with",
            feature = "getters",
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml"
        ))]
        struct_opt_set,
        #[cfg(any(
            feature = "with",
            feature = "getters",
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml"
        ))]
        field_opts,
        #[cfg(any(
            feature = "with",
            feature = "getters",
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml"
        ))]
        field_opt_set,
        #[cfg(feature = "enum-str")]
        enum_opts: string_list(doc, "options", "enum"),
        #[cfg(feature = "enum-str")]
        variant_opts: string_list(doc, "options", "variant"),
        #[cfg(feature = "builder")]
        fn_builder_opts: string_list(doc, "options", "fn_builder"),
        #[cfg(feature = "enum-str")]
        case_styles: string_list(doc, "options", "case_styles"),
    }
}

#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
fn load_leaves(doc: &Document<&'static str>) -> BTreeMap<String, LeafClass> {
    [
        ("bool", LeafClass::Bool),
        ("copy", LeafClass::CopyPrim),
        ("owned_string", LeafClass::OwnedString),
        ("owned_path", LeafClass::OwnedPath),
    ]
    .into_iter()
    .flat_map(|(key, class)| {
        string_list(doc, "leaves", key)
            .into_iter()
            .map(move |name| (name, class))
    })
    .collect()
}

#[cfg(any(feature = "with", feature = "builder"))]
fn load_containers(doc: &Document<&'static str>) -> BTreeMap<String, ContainerArity> {
    [
        ("sequence", ContainerArity::Sequence),
        ("map", ContainerArity::Map),
    ]
    .into_iter()
    .flat_map(|(key, arity)| {
        string_list(doc, "containers", key)
            .into_iter()
            .map(move |name| (name, arity))
    })
    .collect()
}

#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
fn load_format_aliases(doc: &Document<&'static str>) -> BTreeMap<String, String> {
    doc.get("formats")
        .and_then(Item::as_table_like)
        .into_iter()
        .flat_map(|table| table.iter())
        .flat_map(|(canonical, item)| {
            item.as_array().into_iter().flat_map(move |array| {
                array
                    .iter()
                    .filter_map(Value::as_str)
                    .map(move |alias| (alias.to_owned(), canonical.to_owned()))
            })
        })
        .collect()
}

#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
fn load_duration_specs(doc: &Document<&'static str>) -> Vec<DurationSpec> {
    doc.get("durations")
        .and_then(Item::as_table_like)
        .and_then(|table| table.get("specs"))
        .and_then(Item::as_array)
        .into_iter()
        .flat_map(|rows| rows.iter())
        .filter_map(|row| {
            let tuple = row.as_array()?;
            let suffix = tuple.get(0)?.as_str()?.to_owned();
            let ctor = tuple.get(1)?.as_str()?.to_owned();
            let scale = u64::try_from(tuple.get(2)?.as_integer()?).ok()?;
            Some(DurationSpec {
                suffix,
                ctor,
                scale,
            })
        })
        .collect()
}

fn string_entry(doc: &Document<&'static str>, section: &str, key: &str) -> String {
    doc.get(section)
        .and_then(Item::as_table_like)
        .and_then(|table| table.get(key))
        .and_then(Item::as_str)
        .map_or_default(str::to_owned)
}

fn string_list(doc: &Document<&'static str>, section: &str, key: &str) -> Vec<String> {
    doc.get(section)
        .and_then(Item::as_table_like)
        .and_then(|table| table.get(key))
        .and_then(Item::as_array)
        .into_iter()
        .flat_map(|array| array.iter())
        .filter_map(|entry| entry.as_str().map(str::to_owned))
        .collect()
}
