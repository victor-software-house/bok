//! Drift guard proving `generated/schemas/bok.schema.json` matches
//! `codegen/schema/config.toml` and `codegen/schema/defaults.toml`.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, iter,
};

use rstest::{fixture, rstest};
use serde_json::Value as JsonValue;

use crate::{
    repo_root,
    schema::{config::ConfigSchema, defaults::DefaultsSchema, load_toml},
    schema_dir,
};

#[fixture]
#[once]
fn generated_bok_schema() -> JsonValue {
    let path = repo_root().join("generated/schemas/bok.schema.json");
    let raw = fs::read_to_string(&path).expect("generated/schemas/bok.schema.json");
    serde_json::from_str(&raw).expect("valid JSON Schema")
}

#[fixture]
#[once]
fn config_schema() -> ConfigSchema {
    load_toml(&schema_dir().join("config.toml")).expect("config.toml")
}

#[fixture]
#[once]
fn defaults_schema() -> DefaultsSchema {
    load_toml(&schema_dir().join("defaults.toml")).expect("defaults.toml")
}

#[rstest]
fn bok_json_schema_root_keys_match_config_toml(
    generated_bok_schema: &JsonValue,
    config_schema: &ConfigSchema,
) {
    let props = generated_bok_schema
        .get("properties")
        .and_then(JsonValue::as_object)
        .expect("root properties object");
    let actual_root: BTreeSet<&str> = props.keys().map(String::as_str).collect();
    let expected_root: BTreeSet<&str> = config_schema
        .root
        .keys
        .iter()
        .chain(config_schema.sections.iter().map(|sec| &sec.name))
        .map(String::as_str)
        .collect();
    assert_eq!(actual_root, expected_root, "root bok.toml keys drifted");
}

#[rstest]
fn bok_json_schema_section_keys_match_config_toml(
    generated_bok_schema: &JsonValue,
    config_schema: &ConfigSchema,
) {
    let props = generated_bok_schema
        .get("properties")
        .and_then(JsonValue::as_object)
        .expect("root properties object");
    let defs = generated_bok_schema
        .get("$defs")
        .and_then(JsonValue::as_object)
        .expect("$defs object");

    let actual_sections: BTreeMap<&str, BTreeSet<&str>> = config_schema
        .sections
        .iter()
        .map(|sec| {
            let sec_ref = props
                .get(&sec.name)
                .and_then(|v| v.get("$ref"))
                .and_then(JsonValue::as_str)
                .expect("section $ref");
            let def_name = sec_ref.strip_prefix("#/$defs/").expect("local $defs ref");
            let keys = defs
                .get(def_name)
                .and_then(|v| v.get("properties"))
                .and_then(JsonValue::as_object)
                .expect("section properties")
                .keys()
                .map(String::as_str)
                .collect();
            (sec.name.as_str(), keys)
        })
        .collect();

    let expected_sections: BTreeMap<&str, BTreeSet<&str>> = config_schema
        .sections
        .iter()
        .map(|sec| {
            let keys = sec
                .fields
                .iter()
                .flat_map(|f| iter::once(&f.key).chain(f.no_key.iter()))
                .map(String::as_str)
                .collect();
            (sec.name.as_str(), keys)
        })
        .collect();

    assert_eq!(
        actual_sections, expected_sections,
        "bok.toml section keys drifted"
    );
}

#[rstest]
fn bok_json_schema_case_styles_match_defaults_toml(
    generated_bok_schema: &JsonValue,
    defaults_schema: &DefaultsSchema,
) {
    let defs = generated_bok_schema
        .get("$defs")
        .and_then(JsonValue::as_object)
        .expect("$defs object");
    let actual_cases: BTreeSet<&str> = defs
        .get("CaseStyleChoice")
        .and_then(|v| v.get("enum"))
        .and_then(JsonValue::as_array)
        .expect("CaseStyleChoice enum")
        .iter()
        .filter_map(JsonValue::as_str)
        .collect();
    let expected_cases: BTreeSet<&str> = defaults_schema
        .case_styles
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(actual_cases, expected_cases, "CaseStyleChoice drifted");
}
