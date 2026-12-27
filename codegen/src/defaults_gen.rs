//! Loads `codegen/schema/defaults.toml` and renders
//! `crates/macros/src/syntax/defaults/generated.rs`.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use askama::Template;
use serde::Deserialize;

use crate::error::CodegenError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DefaultsSchema {
    leaves: LeavesSchema,
    containers: ContainersSchema,
    identifiers: IdentifiersSchema,
    naming: NamingSchema,
    case_styles: Vec<CaseStyleEntry>,
    formats: FormatsSchema,
    durations: Vec<DurationEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LeavesSchema {
    bool: Vec<String>,
    copy: Vec<String>,
    owned_string: Vec<String>,
    owned_path: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ContainersSchema {
    sequence: Vec<String>,
    push_seq: Vec<String>,
    push_back_seq: Vec<String>,
    insert_seq: Vec<String>,
    map: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdentifiersSchema {
    reserved_bare: Vec<String>,
    reserved_builder_fields: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NamingSchema {
    crate_path: String,
    with_prefix: String,
    clear_prefix: String,
    maybe_prefix: String,
    builder_getter_prefix: String,
    getters_prefix: String,
    mut_suffix: String,
    builder_prefix: String,
    builder_suffix: String,
    state_mod_suffix: String,
    state_param: String,
    field_storage_prefix: String,
    call_fn_prefix: String,
    start_fn: String,
    finish_fn: String,
    fn_finish_fn: String,
    to_builder_fn: String,
    defaults_const: String,
    defaults_fn: String,
    partial_prefix: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CaseStyleEntry {
    variant: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FormatsSchema {
    toml: Vec<String>,
    yaml: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DurationEntry {
    suffix: String,
    ctor: String,
    scale: u64,
}

#[derive(Template)]
#[template(path = "defaults.rs.j2", escape = "none")]
struct DefaultsTemplate<'a> {
    schema: &'a DefaultsSchema,
}

/// Generates `crates/macros/src/syntax/defaults/generated.rs` from
/// `codegen/schema/defaults.toml`.
pub(crate) fn render_defaults(schema_path: &Path) -> Result<String, CodegenError> {
    let raw = fs::read_to_string(schema_path).map_err(|source| CodegenError::Read {
        path: schema_path.to_path_buf(),
        source,
    })?;
    let schema: DefaultsSchema =
        toml::from_str(&raw).map_err(|source| CodegenError::ParseSchema {
            path: schema_path.to_path_buf(),
            source,
        })?;
    validate_defaults(&schema)?;
    DefaultsTemplate { schema: &schema }
        .render()
        .map_err(|err| CodegenError::Render {
            template: "defaults.rs.j2",
            detail: err.to_string(),
        })
}

fn validate_defaults(schema: &DefaultsSchema) -> Result<(), CodegenError> {
    let mut leaves = BTreeSet::new();
    for name in schema
        .leaves
        .bool
        .iter()
        .chain(&schema.leaves.copy)
        .chain(&schema.leaves.owned_string)
        .chain(&schema.leaves.owned_path)
    {
        if !leaves.insert(name.as_str()) {
            return Err(CodegenError::InvalidSchema(format!(
                "duplicate leaf type `{name}` in defaults.toml"
            )));
        }
    }

    let mut containers = BTreeSet::new();
    for name in schema
        .containers
        .sequence
        .iter()
        .chain(&schema.containers.map)
    {
        if !containers.insert(name.as_str()) {
            return Err(CodegenError::InvalidSchema(format!(
                "duplicate container `{name}` in defaults.toml"
            )));
        }
    }

    let mut appends = BTreeSet::new();
    for name in schema
        .containers
        .push_seq
        .iter()
        .chain(&schema.containers.push_back_seq)
        .chain(&schema.containers.insert_seq)
        .chain(&schema.containers.map)
    {
        if !appends.insert(name.as_str()) {
            return Err(CodegenError::InvalidSchema(format!(
                "duplicate append container `{name}` in defaults.toml"
            )));
        }
    }

    let mut case_names = BTreeSet::new();
    for style in &schema.case_styles {
        if !case_names.insert(style.name.as_str()) {
            return Err(CodegenError::InvalidSchema(format!(
                "duplicate case style `{}` in defaults.toml",
                style.name
            )));
        }
    }

    Ok(())
}
