//! Loads TOML schemas and writes JSON Schema files.

pub(crate) mod bok;
pub(crate) mod config;
pub(crate) mod defaults;
pub(crate) mod grammar;

use std::fs;
use std::path::Path;

use schemars::generate::SchemaSettings;
use schemars::transform::RecursiveTransform;
use schemars::{JsonSchema, Schema};
use serde::de::DeserializeOwned;
use serde_json::{Map as JsonMap, Value as JsonValue};

use crate::error::CodegenError;

/// Loads one TOML file into its Rust struct.
pub(crate) fn load_toml<T: DeserializeOwned>(path: &Path) -> Result<T, CodegenError> {
    let raw = fs::read_to_string(path).map_err(|source| CodegenError::Read {
        path: path.to_path_buf(),
        source,
    })?;
    toml::from_str(&raw).map_err(|source| CodegenError::ParseSchema {
        path: path.to_path_buf(),
        source,
    })
}

/// Builds a TOML JSON Schema 2020-12 value from `T`, dropping `null` branches.
pub(crate) fn toml_schema_for<T: JsonSchema>() -> Schema {
    SchemaSettings::draft2020_12()
        .with_transform(RecursiveTransform(drop_toml_null))
        .into_generator()
        .into_root_schema_for::<T>()
}

/// Builds and pretty-prints a TOML JSON Schema with a trailing newline.
pub(crate) fn render_toml_schema<T: JsonSchema>(rel_path: &str) -> Result<String, CodegenError> {
    let schema = toml_schema_for::<T>();
    let mut rendered =
        serde_json::to_string_pretty(&schema).map_err(|source| CodegenError::SerializeSchema {
            path: rel_path.to_owned(),
            source,
        })?;
    rendered.push('\n');
    Ok(rendered)
}

/// Drops `"null"` from `Option<T>` schemas so TOML tools treat them as optional
/// keys.
fn drop_toml_null(schema: &mut Schema) {
    let Some(obj) = schema.as_object_mut() else {
        return;
    };
    strip_null_from_type_array(obj);
    strip_null_from_combinator(obj, "anyOf");
    strip_null_from_combinator(obj, "oneOf");
}

fn strip_null_from_type_array(obj: &mut JsonMap<String, JsonValue>) {
    let Some(JsonValue::Array(types)) = obj.get_mut("type") else {
        return;
    };
    types.retain(|entry| entry.as_str() != Some("null"));
    if types.len() == 1
        && let Some(only) = types.pop()
    {
        obj.insert(String::from("type"), only);
    }
}

fn strip_null_from_combinator(obj: &mut JsonMap<String, JsonValue>, keyword: &str) {
    let Some(JsonValue::Array(branches)) = obj.get_mut(keyword) else {
        return;
    };
    let had_null = branches.iter().any(is_null_branch);
    if !had_null {
        return;
    }
    branches.retain(|branch| !is_null_branch(branch));
    if branches.len() == 1
        && let Some(JsonValue::Object(inner)) = branches.pop()
    {
        obj.remove(keyword);
        for (key, val) in inner {
            obj.entry(key).or_insert(val);
        }
    }
}

fn is_null_branch(value: &JsonValue) -> bool {
    value.as_object().is_some_and(|map| {
        map.len() == 1 && map.get("type").and_then(JsonValue::as_str) == Some("null")
    })
}
