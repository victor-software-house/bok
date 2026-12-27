//! Loader helpers for `defaults.toml` tables.

#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use std::collections::BTreeMap;

#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
use super::DurationSpec;
#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use super::LeafClass;
use super::parser::{StaticToml, TomlAtom};
#[cfg(any(feature = "with", feature = "builder"))]
use super::{AppendMethod, ContainerArity};
use super::{NamingDefaults, OptionTables};

pub(super) fn load_naming(doc: &StaticToml) -> NamingDefaults {
    NamingDefaults {
        #[cfg(any(
            feature = "builder",
            feature = "enum-str",
            feature = "defaults-toml",
            feature = "defaults-yaml"
        ))]
        crate_path: string_entry(doc, "naming", "crate_path"),
        #[cfg(feature = "with")]
        with_prefix: string_entry(doc, "naming", "with_prefix"),
        #[cfg(any(feature = "with", feature = "builder"))]
        clear_prefix: string_entry(doc, "naming", "clear_prefix"),
        #[cfg(any(feature = "with", feature = "builder"))]
        maybe_prefix: string_entry(doc, "naming", "maybe_prefix"),
        #[cfg(any(feature = "with", feature = "builder"))]
        bool_setter_prefix: string_entry(doc, "naming", "bool_setter_prefix"),
        #[cfg(feature = "builder")]
        builder_getter_prefix: string_entry(doc, "naming", "builder_getter_prefix"),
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

pub(super) fn load_options(doc: &StaticToml) -> OptionTables {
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
pub(super) fn load_leaves(doc: &StaticToml) -> BTreeMap<String, LeafClass> {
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
pub(super) fn load_containers(doc: &StaticToml) -> BTreeMap<String, ContainerArity> {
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

#[cfg(any(feature = "with", feature = "builder"))]
pub(super) fn load_append_methods(doc: &StaticToml) -> BTreeMap<String, AppendMethod> {
    [
        ("push_seq", AppendMethod::Push),
        ("push_back_seq", AppendMethod::PushBack),
        ("insert_seq", AppendMethod::InsertSet),
        ("map", AppendMethod::InsertMap),
    ]
    .into_iter()
    .flat_map(|(key, method)| {
        string_list(doc, "containers", key)
            .into_iter()
            .map(move |name| (name, method))
    })
    .collect()
}

#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
pub(super) fn load_format_aliases(doc: &StaticToml) -> BTreeMap<String, String> {
    doc.get("formats")
        .into_iter()
        .flat_map(|table| table.iter())
        .flat_map(|(canonical, value)| {
            value
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(TomlAtom::as_str)
                .map(move |alias| (alias.to_owned(), canonical.clone()))
        })
        .collect()
}

#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
pub(super) fn load_duration_specs(doc: &StaticToml) -> Vec<DurationSpec> {
    doc.get("durations")
        .and_then(|table| table.get("specs"))
        .and_then(TomlAtom::as_array)
        .into_iter()
        .flatten()
        .filter_map(|row| {
            let tuple = row.as_array()?;
            let suffix = tuple.first()?.as_str()?.to_owned();
            let ctor = tuple.get(1)?.as_str()?.to_owned();
            let scale = tuple.get(2)?.as_int()?;
            Some(DurationSpec {
                suffix,
                ctor,
                scale,
            })
        })
        .collect()
}

pub(super) fn string_entry(doc: &StaticToml, section: &str, key: &str) -> String {
    doc.get(section)
        .and_then(|table| table.get(key))
        .and_then(TomlAtom::as_str)
        .map_or_default(str::to_owned)
}

pub(super) fn string_list(doc: &StaticToml, section: &str, key: &str) -> Vec<String> {
    doc.get(section)
        .and_then(|table| table.get(key))
        .and_then(TomlAtom::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.as_str().map(str::to_owned))
        .collect()
}
