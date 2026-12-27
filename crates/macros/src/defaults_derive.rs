//! Code generation for `#[derive(bok::Defaults)]`.
//!
//! Reads TOML or YAML files at compile time and checks keys against the struct.
//! Emits pure Rust `Default`, `const`, and named presets with no runtime
//! parser.

mod emit;
mod emit_inline;
mod emit_scalar;
mod node;
mod options;
mod presets;
mod render;
mod resolve;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::{env, fs};

use node::{ConfigNode, SourceFormat, parse_source};
use options::{DefaultsFieldOptions, DefaultsOptions, DefaultsPlan, ResolvedPreset};
use proc_macro2::{Span, TokenStream};
use render::{RenderedPreset, emit_impls};
use resolve::resolve_preset_fields;
use syn::{DeriveInput, Result, parse2};

use crate::attr::named_fields;
use crate::config::CrateConfig;
use crate::error::MacroError;

/// Expands `#[derive(Defaults)]` by reading configured files relative to
/// `CARGO_MANIFEST_DIR`.
pub(crate) fn expand(input: TokenStream) -> Result<TokenStream> {
    let parsed: DeriveInput = parse2(input)?;
    let _fields = named_fields(&parsed, "Defaults")?;
    let config = CrateConfig::for_current_crate(parsed.ident.span())?;
    let plan = DefaultsOptions::parse(&parsed.attrs)?.into_plan(&parsed, &config)?;

    let manifest_dir = env::var("CARGO_MANIFEST_DIR").map_err(|err| MacroError::InvalidUsage {
        message: format!(
            "`CARGO_MANIFEST_DIR` is not set; cannot resolve defaults file path: {err}"
        ),
        help: None,
        span: parsed.ident.span(),
    })?;

    expand_with_loader(
        &parsed,
        &plan,
        &config,
        |file_rel, format_override, span| {
            let abs_path = PathBuf::from(&manifest_dir).join(file_rel);
            let raw = fs::read_to_string(&abs_path).map_err(|err| MacroError::InvalidUsage {
                message: format!("cannot read defaults file `{file_rel}`: {err}"),
                help: None,
                span,
            })?;
            let format = match format_override {
                Some(fmt) => fmt,
                None => SourceFormat::detect(&abs_path, span)?,
            };
            parse_source(&raw, format, file_rel, span)
        },
    )
}

#[cfg(test)]
pub(super) fn expand_from_sources(
    parsed: &DeriveInput,
    config: &CrateConfig,
    sources: &BTreeMap<&str, (&str, SourceFormat)>,
) -> Result<TokenStream> {
    let plan = DefaultsOptions::parse(&parsed.attrs)?.into_plan(parsed, config)?;
    expand_with_loader(parsed, &plan, config, |file_rel, format_override, span| {
        let Some((raw, default_fmt)) = sources.get(file_rel) else {
            return Err(MacroError::InvalidUsage {
                message: format!("cannot read defaults file `{file_rel}`: not in test fixture map"),
                help: None,
                span,
            }
            .into());
        };
        let format = format_override.unwrap_or(*default_fmt);
        parse_source(raw, format, file_rel, span)
    })
}

fn expand_with_loader(
    parsed: &DeriveInput,
    plan: &DefaultsPlan,
    config: &CrateConfig,
    mut load: impl FnMut(&str, Option<SourceFormat>, Span) -> Result<ConfigNode>,
) -> Result<TokenStream> {
    let fields = named_fields(parsed, "Defaults")?;
    let selected = plan.selection.select_fields(
        &fields,
        "defaults",
        |field| DefaultsFieldOptions::parse(&field.attrs),
        DefaultsFieldOptions::mark_state,
    )?;

    let mut parsed_files: BTreeMap<(String, Option<SourceFormat>), ConfigNode> = BTreeMap::new();
    let mut rendered_presets = Vec::with_capacity(plan.presets.len());

    for preset in &plan.presets {
        let cache_key = (preset.file_rel.clone(), preset.format);
        if !parsed_files.contains_key(&cache_key) {
            let root = load(&preset.file_rel, preset.format, preset.file_span)?;
            parsed_files.insert(cache_key.clone(), root);
        }
        let Some(root) = parsed_files.get(&cache_key) else {
            continue;
        };
        let section = match &preset.section {
            Some((path, span)) => {
                root.lookup_dot_path(path)
                    .ok_or_else(|| MacroError::InvalidUsage {
                        message: format!("section `{path}` not found in `{}`", preset.file_rel),
                        help: None,
                        span: *span,
                    })?
            }
            None => root,
        };
        let section_map = section.as_map().ok_or_else(|| MacroError::InvalidUsage {
            message: format!(
                "defaults target in `{}` must be a table or mapping",
                preset.file_rel
            ),
            help: None,
            span: preset.file_span,
        })?;

        let field_inits =
            resolve_preset_fields(&selected, preset, &plan.crate_path, section, section_map)?;
        rendered_presets.push(RenderedPreset {
            spec: preset,
            field_inits,
        });
    }

    Ok(emit_impls(parsed, config, &rendered_presets))
}
