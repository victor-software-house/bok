//! Renders `crates/macros/src/syntax/config/generated.rs` from
//! [`ConfigSchema`].

use std::collections::{BTreeMap, BTreeSet};

use askama::Template;

use super::render_template;
use crate::error::CodegenError;
use crate::schema::config::{
    ConfigSchema, EnumParserSchema, FieldParser, RootSchema, SectionFieldSchema, SectionSchema,
};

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
    parser: FieldParser,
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

/// Renders `crates/macros/src/syntax/config/generated.rs`.
pub(crate) fn render_config(
    schema: &ConfigSchema,
    cfgs: &BTreeMap<String, String>,
) -> Result<String, CodegenError> {
    let (enums, enum_fns) = lower_enums(&schema.enums)?;
    let root_keys = collect_root_keys(&schema.root, &schema.sections)?;
    let sections = schema
        .sections
        .iter()
        .map(|sec| lower_section(sec, cfgs, &enum_fns))
        .collect::<Result<Vec<_>, _>>()?;

    render_template(
        "config_schema.rs.j2",
        ConfigTemplate {
            root_keys,
            enums,
            sections,
        },
    )
}

fn lower_enums(
    entries: &[EnumParserSchema],
) -> Result<(Vec<EnumParserIr>, BTreeMap<&str, &str>), CodegenError> {
    let mut enum_fns = BTreeMap::new();
    let mut enums = Vec::with_capacity(entries.len());
    for EnumParserSchema {
        name,
        fn_name,
        target,
        choices,
    } in entries
    {
        if enum_fns.insert(name.as_str(), fn_name.as_str()).is_some() {
            return Err(CodegenError::DuplicateEntry {
                category: "config enum",
                name: name.clone(),
                context: String::from("config.toml"),
            });
        }
        let lowered_choices: Vec<(String, String)> = choices
            .iter()
            .map(|choice| (choice.key.clone(), choice.variant.clone()))
            .collect();
        let expected_prose = format_expected_prose(&lowered_choices);
        enums.push(EnumParserIr {
            name: name.clone(),
            fn_name: fn_name.clone(),
            target: target.clone(),
            choices: lowered_choices,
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
            return Err(CodegenError::DuplicateEntry {
                category: "root config key",
                name: key.clone(),
                context: String::from("config.toml"),
            });
        }
        root_keys.push(key.clone());
    }
    for SectionSchema { name, .. } in sections {
        if !seen.insert(name.as_str()) {
            return Err(CodegenError::DuplicateEntry {
                category: "root subtable",
                name: name.clone(),
                context: String::from("config.toml"),
            });
        }
        root_keys.push(name.clone());
    }
    Ok(root_keys)
}

fn lower_section(
    SectionSchema {
        name,
        cfg,
        reject_ambiguous_prefix,
        fields: schema_fields,
    }: &SectionSchema,
    cfgs: &BTreeMap<String, String>,
    enum_fns: &BTreeMap<&str, &str>,
) -> Result<SectionIr, CodegenError> {
    let cfg_expr = cfgs
        .get(cfg)
        .cloned()
        .ok_or_else(|| CodegenError::UnknownCfg {
            cfg: cfg.clone(),
            context: "config section",
            owner: name.clone(),
        })?;
    let mut allowed_keys = Vec::new();
    let mut seen = BTreeSet::new();
    let mut fields = Vec::with_capacity(schema_fields.len());
    for SectionFieldSchema {
        key,
        no_key,
        parser,
        enum_ref,
        on,
        off,
        field,
    } in schema_fields
    {
        if !seen.insert(key.as_str()) {
            return Err(CodegenError::DuplicateEntry {
                category: "config key",
                name: key.clone(),
                context: format!("config section `{name}`"),
            });
        }
        allowed_keys.push(key.clone());
        if let Some(neg) = no_key {
            if !seen.insert(neg.as_str()) {
                return Err(CodegenError::DuplicateEntry {
                    category: "config key",
                    name: neg.clone(),
                    context: format!("config section `{name}`"),
                });
            }
            allowed_keys.push(neg.clone());
        }
        let enum_fn = match enum_ref {
            Some(ref_name) => {
                (*enum_fns
                    .get(ref_name.as_str())
                    .ok_or_else(|| CodegenError::UnknownEnum {
                        section: name.clone(),
                        name: ref_name.clone(),
                    })?)
                .to_owned()
            }
            None => String::new(),
        };
        let var_name = match field.as_str() {
            "setter_prefix" => String::from("builder_setter_affix"),
            "getter_prefix" => String::from("getter_prefix"),
            other => format!("parsed_{other}"),
        };
        fields.push(SectionFieldIr {
            key: key.clone(),
            no_key: no_key.clone().unwrap_or_default(),
            parser: *parser,
            enum_fn,
            on: on.clone().unwrap_or_default(),
            off: off.clone().unwrap_or_default(),
            field: field.clone(),
            var_name,
        });
    }
    let upper_name = name.to_ascii_uppercase();
    Ok(SectionIr {
        const_name: format!("{upper_name}_KEYS"),
        name: name.clone(),
        cfg_expr,
        reject_ambiguous_prefix: *reject_ambiguous_prefix,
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
            let joined = leading.join(", ");
            format!("{joined}, or `{last}`")
        }
    }
}
