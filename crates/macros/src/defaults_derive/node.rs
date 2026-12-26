//! Config tree and TOML or YAML readers.
//!
//! Files parse at compile time inside `bok-macros`.
//! Each format uses its own feature-gated crate (`toml_edit` or `saphyr`).

use std::collections::BTreeMap;
use std::path::Path;

use proc_macro2::Span;
#[cfg(feature = "defaults-yaml")]
use saphyr::{LoadableYamlNode, ScalarOwned, YamlOwned};
use syn::{Error, Result};
#[cfg(feature = "defaults-toml")]
use toml_edit::{Document, Item, Value};

use crate::defaults::MacroDefaults;

/// Supported declarative defaults file formats.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SourceFormat {
    Toml,
    Yaml,
}

impl SourceFormat {
    pub(crate) fn from_name(raw: &str, span: Span) -> Result<Self> {
        let lower = raw.to_ascii_lowercase();
        match MacroDefaults::get().format_canonical(&lower) {
            Some("toml") => Ok(Self::Toml),
            Some("yaml") => Ok(Self::Yaml),
            _ => Err(Error::new(
                span,
                format!("unsupported `format` `{raw}`; expected `toml` or `yaml`"),
            )),
        }
    }

    pub(crate) fn detect(path: &Path, span: Span) -> Result<Self> {
        let Some(ext) = path
            .extension()
            .and_then(|value| value.to_str())
            .map(str::to_ascii_lowercase)
        else {
            return Err(Error::new(
                span,
                r#"cannot infer format from path without an extension; pass `#[bok(format = "toml")]` or `#[bok(format = "yaml")]`"#,
            ));
        };
        match MacroDefaults::get().format_canonical(&ext) {
            Some("toml") => Ok(Self::Toml),
            Some("yaml") => Ok(Self::Yaml),
            _ => Err(Error::new(
                span,
                format!(
                    r#"cannot infer format from extension `.{ext}`; pass `#[bok(format = "toml")]` or `#[bok(format = "yaml")]`"#
                ),
            )),
        }
    }
}

/// Format-agnostic tree produced from a declarative defaults file.
#[derive(Clone)]
pub(crate) enum ConfigNode {
    Null,
    Bool(bool),
    Int(i128),
    Float(f64),
    Str(String),
    Seq(Vec<Self>),
    Map(BTreeMap<String, Self>),
}

impl ConfigNode {
    pub(crate) const fn label(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool(_) => "boolean",
            Self::Int(_) => "integer",
            Self::Float(_) => "float",
            Self::Str(_) => "string",
            Self::Seq(_) => "array",
            Self::Map(_) => "table/mapping",
        }
    }

    pub(crate) fn lookup_dot_path(&self, dot_path: &str) -> Option<&Self> {
        let mut cursor = self;
        for segment in dot_path.split('.') {
            let Self::Map(entries) = cursor else {
                return None;
            };
            cursor = entries.get(segment)?;
        }
        Some(cursor)
    }

    pub(crate) fn as_map(&self) -> Option<&BTreeMap<String, Self>> {
        match self {
            Self::Map(entries) => Some(entries),
            Self::Null
            | Self::Bool(_)
            | Self::Int(_)
            | Self::Float(_)
            | Self::Str(_)
            | Self::Seq(_) => None,
        }
    }
}

/// Parses `raw` into a [`ConfigNode`] using the feature-gated parser for
/// `format`.
pub(crate) fn parse_source(
    raw: &str,
    format: SourceFormat,
    path_label: &str,
    span: Span,
) -> Result<ConfigNode> {
    match format {
        SourceFormat::Toml => parse_toml(raw, path_label, span),
        SourceFormat::Yaml => parse_yaml(raw, path_label, span),
    }
}

#[cfg(feature = "defaults-toml")]
fn parse_toml(raw: &str, path_label: &str, span: Span) -> Result<ConfigNode> {
    let doc = Document::parse(raw.to_owned()).map_err(|err| {
        Error::new(
            span,
            format!("failed to parse TOML defaults `{path_label}`: {err}"),
        )
    })?;
    toml_table_to_node(doc.as_table().iter(), path_label, span)
}

#[cfg(not(feature = "defaults-toml"))]
fn parse_toml(_raw: &str, path_label: &str, span: Span) -> Result<ConfigNode> {
    Err(Error::new(
        span,
        format!(
            "cannot read TOML file `{path_label}`: enable the `defaults-toml` feature on `bok`"
        ),
    ))
}

#[cfg(feature = "defaults-toml")]
fn toml_table_to_node<'a>(
    entries: impl Iterator<Item = (&'a str, &'a Item)>,
    path_label: &str,
    span: Span,
) -> Result<ConfigNode> {
    let mut map = BTreeMap::new();
    for (key, item) in entries {
        map.insert(key.to_owned(), toml_item_to_node(item, path_label, span)?);
    }
    Ok(ConfigNode::Map(map))
}

#[cfg(feature = "defaults-toml")]
fn toml_item_to_node(item: &Item, path_label: &str, span: Span) -> Result<ConfigNode> {
    match item {
        Item::None => Ok(ConfigNode::Null),
        Item::Value(value) => match value {
            Value::Boolean(flag) => Ok(ConfigNode::Bool(*flag.value())),
            Value::Integer(num) => Ok(ConfigNode::Int(i128::from(*num.value()))),
            Value::Float(num) => Ok(ConfigNode::Float(*num.value())),
            Value::String(text) => Ok(ConfigNode::Str(text.value().clone())),
            Value::Datetime(dt) => Ok(ConfigNode::Str(dt.value().to_string())),
            Value::Array(arr) => {
                let mut seq = Vec::with_capacity(arr.len());
                for elem in arr {
                    seq.push(toml_item_to_node(
                        &Item::Value(elem.clone()),
                        path_label,
                        span,
                    )?);
                }
                Ok(ConfigNode::Seq(seq))
            }
            Value::InlineTable(tbl) => {
                let mut map = BTreeMap::new();
                for (key, val) in tbl {
                    map.insert(
                        key.to_owned(),
                        toml_item_to_node(&Item::Value(val.clone()), path_label, span)?,
                    );
                }
                Ok(ConfigNode::Map(map))
            }
        },
        Item::Table(tbl) => toml_table_to_node(tbl.iter(), path_label, span),
        Item::ArrayOfTables(arr) => {
            let mut seq = Vec::with_capacity(arr.len());
            for tbl in arr {
                seq.push(toml_table_to_node(tbl.iter(), path_label, span)?);
            }
            Ok(ConfigNode::Seq(seq))
        }
    }
}

#[cfg(feature = "defaults-yaml")]
fn parse_yaml(raw: &str, path_label: &str, span: Span) -> Result<ConfigNode> {
    let docs = YamlOwned::load_from_str(raw).map_err(|err| {
        Error::new(
            span,
            format!("failed to parse YAML defaults `{path_label}`: {err}"),
        )
    })?;
    let mut iter = docs.into_iter();
    let Some(first) = iter.next() else {
        return Ok(ConfigNode::Map(BTreeMap::new()));
    };
    if iter.next().is_some() {
        return Err(Error::new(
            span,
            format!("YAML defaults `{path_label}` must contain a single document"),
        ));
    }
    yaml_to_node(first, path_label, span)
}

#[cfg(not(feature = "defaults-yaml"))]
fn parse_yaml(_raw: &str, path_label: &str, span: Span) -> Result<ConfigNode> {
    Err(Error::new(
        span,
        format!(
            "cannot read YAML file `{path_label}`: enable the `defaults-yaml` feature on `bok`"
        ),
    ))
}

#[cfg(feature = "defaults-yaml")]
fn yaml_to_node(yaml: YamlOwned, path_label: &str, span: Span) -> Result<ConfigNode> {
    match yaml {
        YamlOwned::Value(scalar) => match scalar {
            ScalarOwned::Null => Ok(ConfigNode::Null),
            ScalarOwned::Boolean(flag) => Ok(ConfigNode::Bool(flag)),
            ScalarOwned::Integer(num) => Ok(ConfigNode::Int(i128::from(num))),
            ScalarOwned::FloatingPoint(num) => Ok(ConfigNode::Float(num.into_inner())),
            ScalarOwned::String(text) => Ok(ConfigNode::Str(text)),
        },
        YamlOwned::Sequence(elems) => {
            let mut seq = Vec::with_capacity(elems.len());
            for elem in elems {
                seq.push(yaml_to_node(elem, path_label, span)?);
            }
            Ok(ConfigNode::Seq(seq))
        }
        YamlOwned::Mapping(entries) => {
            let mut map = BTreeMap::new();
            for (key_node, val_node) in entries {
                let key = yaml_key_string(key_node, path_label, span)?;
                map.insert(key, yaml_to_node(val_node, path_label, span)?);
            }
            Ok(ConfigNode::Map(map))
        }
        YamlOwned::Tagged(_, inner) => yaml_to_node(*inner, path_label, span),
        YamlOwned::Representation(raw, _, _) => Ok(ConfigNode::Str(raw)),
        YamlOwned::Alias(_) | YamlOwned::BadValue => Err(Error::new(
            span,
            format!("unsupported YAML construct in `{path_label}`"),
        )),
    }
}

#[cfg(feature = "defaults-yaml")]
fn yaml_key_string(key: YamlOwned, path_label: &str, span: Span) -> Result<String> {
    match key {
        YamlOwned::Value(ScalarOwned::String(text)) => Ok(text),
        YamlOwned::Value(ScalarOwned::Integer(num)) => Ok(num.to_string()),
        YamlOwned::Value(ScalarOwned::Boolean(flag)) => Ok(flag.to_string()),
        YamlOwned::Value(ScalarOwned::Null | ScalarOwned::FloatingPoint(_))
        | YamlOwned::Representation(_, _, _)
        | YamlOwned::Sequence(_)
        | YamlOwned::Mapping(_)
        | YamlOwned::Tagged(_, _)
        | YamlOwned::Alias(_)
        | YamlOwned::BadValue => Err(Error::new(
            span,
            format!("YAML mapping keys in `{path_label}` must be strings"),
        )),
    }
}
