//! Error type for `bok-codegen`.

use std::fmt::{self, Display, Formatter};
use std::io;
use std::path::PathBuf;

use thiserror::Error;
use toml::de::Error as TomlError;

/// List of stale generated files reported under `--check`.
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
    /// Failed to read a schema or target file.
    #[error("read {}: {source}", path.display())]
    Read { path: PathBuf, source: io::Error },
    /// Failed to write a generated file.
    #[error("write {}: {source}", path.display())]
    Write { path: PathBuf, source: io::Error },
    /// Failed to parse a TOML schema file.
    #[error("parse schema {}: {source}", path.display())]
    ParseSchema { path: PathBuf, source: TomlError },
    /// Schema failed semantic validation (duplicate keyword, missing
    /// reference).
    #[error("invalid schema: {0}")]
    InvalidSchema(String),
    /// Askama template rendering failed.
    #[error("render template {template}: {detail}")]
    Render {
        template: &'static str,
        detail: String,
    },
    /// Running `rustfmt` on generated source failed.
    #[error("format generated {path}: {detail}")]
    Format { path: String, detail: String },
    /// Generated files differ from the checked-in versions under `--check`.
    #[error("generated files are out of date; run `mise run codegen`{0}")]
    OutOfDate(StaleFiles),
}
