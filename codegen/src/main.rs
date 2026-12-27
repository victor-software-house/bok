//! Builds `bok-macros` Rust source files from `codegen/schema/*.toml`.

mod config_gen;
mod defaults_gen;
mod error;
mod grammar_gen;
mod grammar_schema;

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::{env, fs};

use crate::config_gen::render_config;
use crate::defaults_gen::render_defaults;
use crate::error::{CodegenError, StaleFiles};
use crate::grammar_gen::{load_grammar_schema, render_grammars};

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
    let mode = if env::args().any(|arg| arg == "--check") {
        RunMode::Check
    } else {
        RunMode::Write
    };
    let root = repo_root();
    let schema_dir = root.join("codegen/schema");

    let grammar_schema = load_grammar_schema(&schema_dir.join("grammar.toml"))?;
    let mut files: BTreeMap<String, String> = render_grammars(&grammar_schema)?;
    files.insert(
        String::from("crates/macros/src/syntax/config/generated.rs"),
        render_config(&schema_dir.join("config.toml"), &grammar_schema.cfgs)?,
    );
    files.insert(
        String::from("crates/macros/src/syntax/defaults/generated.rs"),
        render_defaults(&schema_dir.join("defaults.toml"))?,
    );

    let rustfmt_config = root.join("rustfmt.toml");
    let mut stale = Vec::new();
    let mut written = 0usize;

    for (rel_path, raw_source) in files {
        let formatted = format_rust(&rel_path, &raw_source, &rustfmt_config)?;
        let dest = root.join(&rel_path);
        let current = fs::read_to_string(&dest).ok();
        if current.as_deref() == Some(formatted.as_str()) {
            continue;
        }
        match mode {
            RunMode::Check => stale.push(rel_path.clone()),
            RunMode::Write => {
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent).map_err(|source| CodegenError::Write {
                        path: parent.to_path_buf(),
                        source,
                    })?;
                }
                fs::write(&dest, formatted)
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

fn format_rust(
    rel_path: &str,
    source: &str,
    rustfmt_config: &Path,
) -> Result<String, CodegenError> {
    let mut cmd = Command::new("rustfmt");
    if let Ok(toolchain) = env::var("RUSTFMT_TOOLCHAIN")
        && !toolchain.is_empty()
    {
        cmd.arg(toolchain);
    }
    cmd.arg("--edition")
        .arg("2024")
        .arg("--config-path")
        .arg(rustfmt_config)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|err| CodegenError::Format {
        path: rel_path.to_owned(),
        detail: format!("failed to spawn rustfmt: {err}"),
    })?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(source.as_bytes())
            .map_err(|err| CodegenError::Format {
                path: rel_path.to_owned(),
                detail: format!("failed writing stdin to rustfmt: {err}"),
            })?;
    }
    let output = child
        .wait_with_output()
        .map_err(|err| CodegenError::Format {
            path: rel_path.to_owned(),
            detail: format!("failed waiting for rustfmt: {err}"),
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(CodegenError::Format {
            path: rel_path.to_owned(),
            detail: format!("rustfmt exited {}: {stderr}", output.status),
        });
    }
    String::from_utf8(output.stdout).map_err(|err| CodegenError::Format {
        path: rel_path.to_owned(),
        detail: format!("rustfmt emitted non-UTF-8 output: {err}"),
    })
}

fn repo_root() -> PathBuf {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .map_or_else(|| manifest_dir.to_path_buf(), Path::to_path_buf)
}
