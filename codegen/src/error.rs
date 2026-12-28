//! Structured error type for `bok-codegen`.

use std::fmt::{self, Display, Formatter};
use std::io;
use std::path::PathBuf;

use serde_json::Error as JsonError;
use syn::Error as SynError;
use thiserror::Error;
use toml::de::Error as TomlError;

/// Stale generated files reported under `--check`.
#[derive(Debug)]
pub(crate) struct StaleFiles(pub(crate) Vec<String>);

impl Display for StaleFiles {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        for path in &self.0 {
            writeln!(f)?;
            write!(f, "  stale: {path}")?;
        }
        Ok(())
    }
}

/// Failure returned by `bok-codegen`.
#[derive(Debug, Error)]
pub(crate) enum CodegenError {
    /// Invalid command-line invocation.
    #[error("invalid arguments: {detail}")]
    Usage { detail: &'static str },
    /// Failed to read a schema file.
    #[error("read {}: {source}", path.display())]
    Read { path: PathBuf, source: io::Error },
    /// Failed to write a generated file.
    #[error("write {}: {source}", path.display())]
    Write { path: PathBuf, source: io::Error },
    /// Failed to parse a TOML schema file.
    #[error("parse schema {}: {source}", path.display())]
    ParseSchema { path: PathBuf, source: TomlError },
    /// Unknown `[cfgs]` alias referenced in a schema.
    #[error("unknown cfg `{cfg}` on {context} `{owner}`")]
    UnknownCfg {
        cfg: String,
        context: &'static str,
        owner: String,
    },
    /// Grammar referenced an undeclared atom.
    #[error("grammar `{grammar}` references unknown atom `{atom}`")]
    UnknownAtom { grammar: String, atom: String },
    /// Config section field referenced an undeclared enum parser.
    #[error("unknown enum_ref `{name}` in config section `{section}`")]
    UnknownEnum { section: String, name: String },
    /// Duplicate key, keyword, atom, or entry in a schema.
    #[error("duplicate {category} `{name}` in {context}")]
    DuplicateEntry {
        category: &'static str,
        name: String,
        context: String,
    },
    /// Required schema field was omitted for the chosen shape/variant.
    #[error("{subject} `{owner}` requires `{field}`")]
    MissingField {
        subject: &'static str,
        owner: String,
        field: &'static str,
    },
    /// Schema-provided Rust syntax fragment failed to parse via `syn`.
    #[error("parse {syntax} `{snippet}` for {context}: {source}")]
    ParseSnippet {
        syntax: &'static str,
        context: String,
        snippet: String,
        #[source]
        source: SynError,
    },
    /// Generated Rust token stream failed to parse via `syn` before formatting.
    #[error("parse generated Rust `{path}`: {source}")]
    ParseGenerated {
        path: String,
        #[source]
        source: SynError,
    },
    /// Serializing a JSON Schema file failed.
    #[error("serialize schema `{path}`: {source}")]
    SerializeSchema {
        path: String,
        #[source]
        source: JsonError,
    },
    /// Generated files differ from the checked-in versions under `--check`.
    #[error("generated files are out of date; run `mise run codegen`{0}")]
    OutOfDate(StaleFiles),
}
