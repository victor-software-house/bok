//! Loads TOML schema data into `bok-codegen`.
//!
//! Schema definitions under `schemas/*.cue` own structural checks and export
//! Draft 2020-12 JSON Schemas to `generated/schemas/*.schema.json`. The Rust
//! `serde::Deserialize` structs in `config`, `defaults`, and `grammar` are a
//! temporary stopgap until `cue-rs` generates them directly from `schemas/`.

#[cfg(test)]
mod bok;
pub(crate) mod config;
pub(crate) mod defaults;
pub(crate) mod grammar;

use std::{fs, path::Path};

use serde::de::DeserializeOwned;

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
