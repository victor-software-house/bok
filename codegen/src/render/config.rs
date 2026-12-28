//! Lowers [`ConfigSchema`] and emits
//! `crates/macros/src/syntax/config/generated.rs`.

mod emit;
mod sections;

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::TokenStream;

use self::emit::emit_config;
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

enum FieldParserIr {
    PrefixPair { no_key: String },
    SuffixPair { no_key: String },
    EnumStr { enum_fn: String },
    Toggle { on: String, off: String },
    CaseStyle,
    RustPath,
    PathArray,
}

struct SectionFieldIr {
    key: String,
    parser: FieldParserIr,
    field: String,
    var_name: String,
}

struct SectionIr {
    name: String,
    const_name: String,
    cfg_expr: String,
    reject_ambiguous_prefix: bool,
    reject_serde_overlap: bool,
    allowed_keys: Vec<String>,
    fields: Vec<SectionFieldIr>,
}

/// Emits `crates/macros/src/syntax/config/generated.rs` as a [`TokenStream`].
pub(crate) fn render_config(
    schema: &ConfigSchema,
    cfgs: &BTreeMap<String, String>,
) -> Result<TokenStream, CodegenError> {
    let (enums, enum_fns) = lower_enums(&schema.enums)?;
    let root_keys = collect_root_keys(&schema.root, &schema.sections)?;
    let sections = schema
        .sections
        .iter()
        .map(|sec| lower_section(sec, cfgs, &enum_fns))
        .collect::<Result<Vec<_>, _>>()?;

    emit_config(&root_keys, &enums, &sections)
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
    for SectionSchema {
        name,
        cfg: _,
        reject_ambiguous_prefix: _,
        reject_serde_overlap: _,
        fields: _,
    } in sections
    {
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
    section: &SectionSchema,
    cfgs: &BTreeMap<String, String>,
    enum_fns: &BTreeMap<&str, &str>,
) -> Result<SectionIr, CodegenError> {
    let SectionSchema {
        name,
        cfg,
        reject_ambiguous_prefix,
        reject_serde_overlap,
        fields: schema_fields,
    } = section;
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
    for entry in schema_fields {
        let SectionFieldSchema {
            key,
            no_key,
            parser: _,
            enum_ref: _,
            on: _,
            off: _,
            field,
        } = entry;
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
        let parser = lower_field_parser(name, entry, enum_fns)?;
        let var_name = match field.as_str() {
            "setter_prefix" => String::from("builder_setter_affix"),
            "getter_prefix" => String::from("getter_prefix"),
            other => format!("parsed_{other}"),
        };
        fields.push(SectionFieldIr {
            key: key.clone(),
            parser,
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
        reject_serde_overlap: *reject_serde_overlap,
        allowed_keys,
        fields,
    })
}

fn lower_field_parser(
    section: &str,
    entry: &SectionFieldSchema,
    enum_fns: &BTreeMap<&str, &str>,
) -> Result<FieldParserIr, CodegenError> {
    let SectionFieldSchema {
        key,
        no_key,
        parser,
        enum_ref,
        on,
        off,
        field: _,
    } = entry;
    let owner = || format!("{section}.{key}");
    match parser {
        FieldParser::PrefixPair => Ok(FieldParserIr::PrefixPair {
            no_key: no_key.clone().ok_or_else(|| CodegenError::MissingField {
                subject: "prefix_pair field",
                owner: owner(),
                field: "no_key",
            })?,
        }),
        FieldParser::SuffixPair => Ok(FieldParserIr::SuffixPair {
            no_key: no_key.clone().ok_or_else(|| CodegenError::MissingField {
                subject: "suffix_pair field",
                owner: owner(),
                field: "no_key",
            })?,
        }),
        FieldParser::EnumStr => {
            let ref_name = enum_ref
                .as_deref()
                .ok_or_else(|| CodegenError::MissingField {
                    subject: "enum_str field",
                    owner: owner(),
                    field: "enum_ref",
                })?;
            let enum_fn = (*enum_fns
                .get(ref_name)
                .ok_or_else(|| CodegenError::UnknownEnum {
                    section: section.to_owned(),
                    name: ref_name.to_owned(),
                })?)
            .to_owned();
            Ok(FieldParserIr::EnumStr { enum_fn })
        }
        FieldParser::Toggle => {
            let on_path = on.clone().ok_or_else(|| CodegenError::MissingField {
                subject: "toggle field",
                owner: owner(),
                field: "on",
            })?;
            let off_path = off.clone().ok_or_else(|| CodegenError::MissingField {
                subject: "toggle field",
                owner: owner(),
                field: "off",
            })?;
            Ok(FieldParserIr::Toggle {
                on: on_path,
                off: off_path,
            })
        }
        FieldParser::CaseStyle => Ok(FieldParserIr::CaseStyle),
        FieldParser::RustPath => Ok(FieldParserIr::RustPath),
        FieldParser::PathArray => Ok(FieldParserIr::PathArray),
    }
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
