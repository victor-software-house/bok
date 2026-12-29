//! Generates `bok-macros` modules from TOML files.

mod error;
mod render;
mod schema;

use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use proc_macro2::TokenStream;

use crate::{
    error::{CodegenError, StaleFiles},
    render::{format_tokens, render_config, render_defaults, render_grammars},
    schema::{config::ConfigSchema, defaults::DefaultsSchema, grammar::GrammarSchema, load_toml},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum RunMode {
    Write,
    Check,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("bok-codegen failed: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), CodegenError> {
    let mode = parse_mode()?;
    let files = build_outputs(&schema_dir())?;
    sync_outputs(&repo_root(), files, mode)
}

fn parse_mode() -> Result<RunMode, CodegenError> {
    let mut args = env::args_os().skip(1);
    match (args.next(), args.next()) {
        (None, _) => Ok(RunMode::Write),
        (Some(flag), None) if flag == "--check" => Ok(RunMode::Check),
        _ => Err(CodegenError::Usage {
            detail: "expected no arguments or `--check`",
        }),
    }
}

fn rust_entry(rel_path: &str, tokens: TokenStream) -> Result<(String, String), CodegenError> {
    Ok((rel_path.to_owned(), format_tokens(rel_path, tokens)?))
}

fn build_outputs(schema_dir: &Path) -> Result<BTreeMap<String, String>, CodegenError> {
    let grammar: GrammarSchema = load_toml(&schema_dir.join("grammar.toml"))?;
    let config: ConfigSchema = load_toml(&schema_dir.join("config.toml"))?;
    let defaults: DefaultsSchema = load_toml(&schema_dir.join("defaults.toml"))?;
    defaults.validate()?;

    let mut files = BTreeMap::new();
    for (rel_path, tokens) in render_grammars(&grammar)? {
        let (path, formatted) = rust_entry(&rel_path, tokens)?;
        files.insert(path, formatted);
    }
    files.extend([
        rust_entry(
            "crates/macros/src/syntax/config/generated.rs",
            render_config(&config, &grammar.cfgs)?,
        )?,
        rust_entry(
            "crates/macros/src/syntax/defaults/generated.rs",
            render_defaults(&defaults)?,
        )?,
    ]);
    Ok(files)
}

fn sync_outputs(
    root: &Path,
    files: BTreeMap<String, String>,
    mode: RunMode,
) -> Result<(), CodegenError> {
    let mut stale = Vec::new();
    let mut written = 0usize;

    for (rel_path, content) in files {
        let dest = root.join(&rel_path);
        if fs::read_to_string(&dest).ok().as_deref() == Some(content.as_str()) {
            continue;
        }
        match mode {
            RunMode::Check => stale.push(rel_path),
            RunMode::Write => {
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent).map_err(|source| CodegenError::Write {
                        path: parent.to_path_buf(),
                        source,
                    })?;
                }
                fs::write(&dest, content)
                    .map_err(|source| CodegenError::Write { path: dest, source })?;
                written += 1;
            }
        }
    }

    if !stale.is_empty() {
        return Err(CodegenError::OutOfDate(StaleFiles(stale)));
    }

    eprintln!("bok-codegen: ok ({written} file(s) updated)");
    Ok(())
}

pub(crate) fn schema_dir() -> PathBuf {
    repo_root().join("codegen/schema")
}

pub(crate) fn repo_root() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .map_or_else(|| manifest_dir.to_path_buf(), Path::to_path_buf)
}
