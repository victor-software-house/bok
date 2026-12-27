//! Drift guard proving `BokConfig`'s derived JSON Schema stays in exact
//! lockstep with `codegen/schema/config.toml` and
//! `codegen/schema/defaults.toml`.

use std::collections::BTreeSet;
use std::iter;

use serde_json::Value as JsonValue;

use super::BokConfig;
use crate::schema::config::ConfigSchema;
use crate::schema::defaults::DefaultsSchema;
use crate::schema::{load_toml, toml_schema_for};
use crate::schema_dir;

#[test]
fn bok_json_schema_matches_config_and_defaults_toml_exactly() {
    let dir = schema_dir();
    let config: ConfigSchema = load_toml(&dir.join("config.toml")).expect("config.toml");
    let defaults: DefaultsSchema = load_toml(&dir.join("defaults.toml")).expect("defaults.toml");

    let generated = toml_schema_for::<BokConfig>().to_value();
    let props = generated
        .get("properties")
        .and_then(JsonValue::as_object)
        .expect("root properties object");

    let actual_root: BTreeSet<&str> = props.keys().map(String::as_str).collect();
    let expected_root: BTreeSet<&str> = config
        .root
        .keys
        .iter()
        .chain(config.sections.iter().map(|sec| &sec.name))
        .map(String::as_str)
        .collect();
    assert_eq!(actual_root, expected_root, "root bok.toml keys drifted");

    let defs = generated
        .get("$defs")
        .and_then(JsonValue::as_object)
        .expect("$defs object");

    for sec in &config.sections {
        let sec_ref = props
            .get(&sec.name)
            .and_then(|v| v.get("$ref"))
            .and_then(JsonValue::as_str)
            .expect("section $ref");
        let def_name = sec_ref.strip_prefix("#/$defs/").expect("local $defs ref");
        let sec_props = defs
            .get(def_name)
            .and_then(|v| v.get("properties"))
            .and_then(JsonValue::as_object)
            .expect("section properties");
        let actual_keys: BTreeSet<&str> = sec_props.keys().map(String::as_str).collect();
        let expected_keys: BTreeSet<&str> = sec
            .fields
            .iter()
            .flat_map(|f| iter::once(&f.key).chain(f.no_key.iter()))
            .map(String::as_str)
            .collect();
        assert_eq!(
            actual_keys, expected_keys,
            "section `[{}]` keys drifted",
            sec.name
        );
    }

    let actual_cases: BTreeSet<&str> = defs
        .get("CaseStyleChoice")
        .and_then(|v| v.get("oneOf"))
        .and_then(JsonValue::as_array)
        .expect("CaseStyleChoice oneOf")
        .iter()
        .filter_map(|v| v.get("const").and_then(JsonValue::as_str))
        .collect();
    let expected_cases: BTreeSet<&str> = defaults
        .case_styles
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(actual_cases, expected_cases, "CaseStyleChoice drifted");
}
