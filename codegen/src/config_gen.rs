//! Loads `codegen/schema/config.toml` and renders
//! `crates/macros/src/syntax/config/generated.rs`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use askama::Template;
use serde::Deserialize;

use crate::error::CodegenError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigSchema {
    enums: Vec<EnumParserSchema>,
    root: RootSchema,
    sections: Vec<SectionSchema>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EnumParserSchema {
    name: String,
    fn_name: String,
    target: String,
    choices: Vec<EnumChoiceSchema>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EnumChoiceSchema {
    key: String,
    variant: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RootSchema {
    keys: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SectionSchema {
    name: String,
    cfg: String,
    #[serde(default)]
    reject_ambiguous_prefix: bool,
    fields: Vec<SectionFieldSchema>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SectionFieldSchema {
    key: String,
    no_key: Option<String>,
    parser: String,
    enum_ref: Option<String>,
    on: Option<String>,
    off: Option<String>,
    field: String,
}

struct EnumParserIr {
    name: String,
    fn_name: String,
    target: String,
    choices: Vec<(String, String)>,
    expected_prose: String,
}

struct SectionFieldIr {
    key: String,
    no_key: String,
    parser: String,
    enum_fn: String,
    on: String,
    off: String,
    field: String,
    var_name: String,
}

struct SectionIr {
    name: String,
    const_name: String,
    cfg_expr: String,
    reject_ambiguous_prefix: bool,
    allowed_keys: Vec<String>,
    fields: Vec<SectionFieldIr>,
}

#[derive(Template)]
#[template(path = "config_schema.rs.j2", escape = "none")]
struct ConfigTemplate {
    root_keys: Vec<String>,
    enums: Vec<EnumParserIr>,
    sections: Vec<SectionIr>,
}

/// Generates `crates/macros/src/syntax/config/generated.rs` from
/// `codegen/schema/config.toml`.
pub(crate) fn render_config(
    schema_path: &Path,
    cfgs: &BTreeMap<String, String>,
) -> Result<String, CodegenError> {
    let raw = fs::read_to_string(schema_path).map_err(|source| CodegenError::Read {
        path: schema_path.to_path_buf(),
        source,
    })?;
    let schema: ConfigSchema =
        toml::from_str(&raw).map_err(|source| CodegenError::ParseSchema {
            path: schema_path.to_path_buf(),
            source,
        })?;

    let (enums, enum_fns) = lower_enums(&schema.enums)?;
    let root_keys = collect_root_keys(&schema.root, &schema.sections)?;
    let sections = schema
        .sections
        .iter()
        .map(|sec| lower_section(sec, cfgs, &enum_fns))
        .collect::<Result<Vec<_>, _>>()?;

    ConfigTemplate {
        root_keys,
        enums,
        sections,
    }
    .render()
    .map_err(|err| CodegenError::Render {
        template: "config_schema.rs.j2",
        detail: err.to_string(),
    })
}

fn lower_enums(
    entries: &[EnumParserSchema],
) -> Result<(Vec<EnumParserIr>, BTreeMap<&str, &str>), CodegenError> {
    let mut enum_fns = BTreeMap::new();
    let mut enums = Vec::with_capacity(entries.len());
    for entry in entries {
        if enum_fns
            .insert(entry.name.as_str(), entry.fn_name.as_str())
            .is_some()
        {
            return Err(CodegenError::InvalidSchema(format!(
                "duplicate config enum `{}`",
                entry.name
            )));
        }
        let choices: Vec<(String, String)> = entry
            .choices
            .iter()
            .map(|choice| (choice.key.clone(), choice.variant.clone()))
            .collect();
        let expected_prose = format_expected_prose(&choices);
        enums.push(EnumParserIr {
            name: entry.name.clone(),
            fn_name: entry.fn_name.clone(),
            target: entry.target.clone(),
            choices,
            expected_prose,
        });
    }
    Ok((enums, enum_fns))
}

fn collect_root_keys(
    root: &RootSchema,
    sections: &[SectionSchema],
) -> Result<Vec<String>, CodegenError> {
    let mut root_keys = Vec::with_capacity(root.keys.len() + sections.len());
    let mut seen = BTreeSet::new();
    for key in &root.keys {
        if !seen.insert(key.as_str()) {
            return Err(CodegenError::InvalidSchema(format!(
                "duplicate root config key `{key}`"
            )));
        }
        root_keys.push(key.clone());
    }
    for sec in sections {
        if !seen.insert(sec.name.as_str()) {
            return Err(CodegenError::InvalidSchema(format!(
                "duplicate root subtable `{}`",
                sec.name
            )));
        }
        root_keys.push(sec.name.clone());
    }
    Ok(root_keys)
}

fn lower_section(
    sec: &SectionSchema,
    cfgs: &BTreeMap<String, String>,
    enum_fns: &BTreeMap<&str, &str>,
) -> Result<SectionIr, CodegenError> {
    let cfg_expr = cfgs.get(&sec.cfg).cloned().ok_or_else(|| {
        CodegenError::InvalidSchema(format!(
            "unknown cfg `{}` on config section `{}`",
            sec.cfg, sec.name
        ))
    })?;
    let mut allowed_keys = Vec::new();
    let mut seen = BTreeSet::new();
    let mut fields = Vec::with_capacity(sec.fields.len());
    for entry in &sec.fields {
        if !seen.insert(entry.key.as_str()) {
            return Err(CodegenError::InvalidSchema(format!(
                "duplicate key `{}` in config section `{}`",
                entry.key, sec.name
            )));
        }
        allowed_keys.push(entry.key.clone());
        if let Some(no_key) = &entry.no_key {
            if !seen.insert(no_key.as_str()) {
                return Err(CodegenError::InvalidSchema(format!(
                    "duplicate key `{no_key}` in config section `{}`",
                    sec.name
                )));
            }
            allowed_keys.push(no_key.clone());
        }
        let enum_fn = match &entry.enum_ref {
            Some(name) => (*enum_fns.get(name.as_str()).ok_or_else(|| {
                CodegenError::InvalidSchema(format!(
                    "unknown enum_ref `{name}` in config section `{}`",
                    sec.name
                ))
            })?)
            .to_owned(),
            None => String::new(),
        };
        let var_name = match entry.field.as_str() {
            "setter_prefix" => String::from("builder_setter_affix"),
            "getter_prefix" => String::from("getter_prefix"),
            other => format!("parsed_{other}"),
        };
        fields.push(SectionFieldIr {
            key: entry.key.clone(),
            no_key: entry.no_key.clone().unwrap_or_default(),
            parser: entry.parser.clone(),
            enum_fn,
            on: entry.on.clone().unwrap_or_default(),
            off: entry.off.clone().unwrap_or_default(),
            field: entry.field.clone(),
            var_name,
        });
    }
    Ok(SectionIr {
        const_name: format!("{}_KEYS", sec.name.to_ascii_uppercase()),
        name: sec.name.clone(),
        cfg_expr,
        reject_ambiguous_prefix: sec.reject_ambiguous_prefix,
        allowed_keys,
        fields,
    })
}

fn format_expected_prose(choices: &[(String, String)]) -> String {
    match choices {
        [] => String::new(),
        [(only, _)] => format!("`{only}`"),
        [(first, _), (second, _)] => format!("`{first}` or `{second}`"),
        many => {
            let Some(((last, _), head)) = many.split_last() else {
                return String::new();
            };
            let leading: Vec<String> = head.iter().map(|(k, _)| format!("`{k}`")).collect();
            format!("{}, or `{last}`", leading.join(", "))
        }
    }
}
