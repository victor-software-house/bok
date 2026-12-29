//! Resolves named `preset(...)` entries for `#[derive(bok::Defaults)]`.

use std::collections::BTreeSet;

use proc_macro2::Span;
use syn::{DeriveInput, Ident, Path as RustPath, Result, Visibility, parse_str};

use super::{
    node::SourceFormat,
    options::{DefaultsOptions, DefaultsPlan, ResolvedPreset, apply_defaults_clause},
    render::RuntimeFnPolicy,
};
use crate::{
    attr::{
        AttrSlot, ConstMode, DefaultImplMode, FieldSelection, UnknownPolicy,
        atoms::{ConstAtom, DefaultImplAtom},
        raw_stem,
        struct_grammar::DefaultsPresetAttr,
    },
    case::{to_screaming_snake_case, to_snake_case},
    error::MacroError,
};

#[derive(Default)]
pub(super) struct PresetEntry {
    span: Option<Span>,
    file: AttrSlot<String>,
    format: AttrSlot<SourceFormat>,
    section: AttrSlot<String>,
    const_mode: AttrSlot<ConstMode>,
    const_name: AttrSlot<Ident>,
    fn_name: AttrSlot<Ident>,
    default_impl: AttrSlot<DefaultImplMode>,
    unknown_policy: AttrSlot<UnknownPolicy>,
    vis: AttrSlot<Visibility>,
}

impl PresetEntry {
    pub(super) fn from_clauses(clauses: Vec<DefaultsPresetAttr>, span: Span) -> Result<Self> {
        let mut entry = Self {
            span: Some(span),
            ..Self::default()
        };
        for clause in clauses {
            match clause {
                DefaultsPresetAttr::Const(ConstAtom(mode, s)) => {
                    entry.const_mode.set(mode, s, "const/no_const")?;
                }
                DefaultsPresetAttr::DefaultImpl(DefaultImplAtom(mode, s)) => {
                    entry.default_impl.set(mode, s, "default/no_default")?;
                }
                DefaultsPresetAttr::Vis(vis, s) => entry.vis.set(vis, s, "vis")?,
                DefaultsPresetAttr::Setting(setting) => apply_defaults_clause(
                    setting,
                    &mut entry.file,
                    &mut entry.format,
                    &mut entry.section,
                    &mut entry.const_name,
                    &mut entry.fn_name,
                    &mut entry.unknown_policy,
                )?,
            }
        }
        Ok(entry)
    }
}

pub(super) fn resolve_multi_presets(
    opts: &DefaultsOptions,
    parsed: &DeriveInput,
    crate_path: RustPath,
    selection: FieldSelection,
    base_const: ConstMode,
    base_unknown: UnknownPolicy,
) -> Result<DefaultsPlan> {
    let forbidden = [
        (opts.section.span(), "section"),
        (opts.fn_name.span(), "fn_name"),
        (opts.const_name.span(), "const_name"),
        (opts.default_impl.span(), "default/no_default"),
    ]
    .into_iter()
    .find_map(|(span, left)| span.map(|s| (s, left)));
    if let Some((span, left)) = forbidden {
        return Err(MacroError::Conflict {
            left,
            right: "preset(...)",
            span,
        }
        .into());
    }

    let base_vis = opts.vis.get().unwrap_or(&parsed.vis);
    let base_ctx = PresetDefaults {
        file: &opts.file,
        format: &opts.format,
        const_mode: base_const,
        unknown_policy: base_unknown,
        vis: base_vis,
        fallback_span: parsed.ident.span(),
    };
    let mut seen = PresetRegistry::default();
    let mut resolved = Vec::with_capacity(opts.presets.len());

    for preset in &opts.presets {
        resolved.push(base_ctx.resolve(preset, &mut seen)?);
    }

    Ok(DefaultsPlan {
        crate_path,
        selection,
        presets: resolved,
    })
}

struct PresetDefaults<'a> {
    file: &'a AttrSlot<String>,
    format: &'a AttrSlot<SourceFormat>,
    const_mode: ConstMode,
    unknown_policy: UnknownPolicy,
    vis: &'a Visibility,
    fallback_span: Span,
}

#[derive(Default)]
struct PresetRegistry {
    has_default: bool,
    fns: BTreeSet<String>,
    consts: BTreeSet<String>,
}

impl PresetDefaults<'_> {
    fn resolve(&self, preset: &PresetEntry, seen: &mut PresetRegistry) -> Result<ResolvedPreset> {
        let preset_span = preset.span.unwrap_or(self.fallback_span);
        let (file_rel, file_span) = preset
            .file
            .pair()
            .or_else(|| self.file.pair())
            .map(|(path, span)| (path.clone(), span))
            .ok_or_else(|| MacroError::InvalidUsage {
                message: String::from(
                    r#"`preset(...)` requires `file = "..."` either on `defaults(...)` or on the preset"#,
                ),
                help: None,
                span: preset_span,
            })?;
        let format = preset.format.copied().or_else(|| {
            (!preset.file.is_set())
                .then(|| self.format.copied())
                .flatten()
        });
        let const_mode = preset.const_mode.unwrap_or(self.const_mode);
        let unknown_policy = preset.unknown_policy.unwrap_or(self.unknown_policy);
        let vis = preset.vis.get().unwrap_or(self.vis).clone();
        let default_impl = preset.default_impl.unwrap_or(DefaultImplMode::Omit);

        if default_impl == DefaultImplMode::Emit {
            if seen.has_default {
                let span = preset.default_impl.span().unwrap_or(preset_span);
                return Err(MacroError::InvalidUsage {
                    message: String::from(
                        "multiple `default` presets in `#[derive(Defaults)]`; at most one preset may implement `Default`",
                    ),
                    help: Some("remove `default` from all but one `preset(...)`"),
                    span,
                }
                .into());
            }
            seen.has_default = true;
        }

        let fn_name = resolve_preset_fn_name(preset, preset_span)?;
        let fn_stem = raw_stem(&fn_name);
        if !seen.fns.insert(fn_stem.clone()) {
            return Err(MacroError::InvalidUsage {
                message: format!("duplicate defaults preset constructor `{fn_stem}`"),
                help: Some(r#"disambiguate with `fn_name = "..."` inside `preset(...)`"#),
                span: fn_name.span(),
            }
            .into());
        }

        let const_name = preset.const_name.get().cloned().unwrap_or_else(|| {
            let upper = to_screaming_snake_case(&fn_stem);
            Ident::new(&upper, fn_name.span())
        });
        if const_mode == ConstMode::Const {
            let const_stem = raw_stem(&const_name);
            if !seen.consts.insert(const_stem.clone()) {
                return Err(MacroError::InvalidUsage {
                    message: format!("duplicate defaults preset constant `{const_stem}`"),
                    help: Some(r#"disambiguate with `const_name = "..."` inside `preset(...)`"#),
                    span: const_name.span(),
                }
                .into());
            }
        }

        Ok(ResolvedPreset {
            file_rel,
            file_span,
            format,
            section: preset.section.pair().map(|(s, sp)| (s.clone(), sp)),
            const_mode,
            const_name,
            fn_name,
            runtime_fn: RuntimeFnPolicy::Emit,
            default_impl,
            unknown_policy,
            vis,
        })
    }
}

fn resolve_preset_fn_name(preset: &PresetEntry, preset_span: Span) -> Result<Ident> {
    preset.fn_name.get().map_or_else(
        || {
            preset.section.pair().map_or_else(
                || {
                    preset.const_name.pair().map_or_else(
                        || {
                            Err(MacroError::InvalidUsage {
                                message: String::from(
                                    r#"`preset(...)` without `section = "..."` requires `fn_name = "..."`"#,
                                ),
                                help: None,
                                span: preset_span,
                            }
                            .into())
                        },
                        |(const_ident, const_span)| {
                            let snake = to_snake_case(&raw_stem(const_ident));
                            parse_inferred_fn_ident(
                                &snake,
                                &format!(r#"`const_name = "{const_ident}"`"#),
                                const_span,
                            )
                        },
                    )
                },
                |(section, sec_span)| {
                    let leaf = section.rsplit('.').next().unwrap_or(section.as_str());
                    let snake = to_snake_case(&leaf.replace('-', "_"));
                    parse_inferred_fn_ident(&snake, &format!("section `{section}`"), sec_span)
                },
            )
        },
        |explicit| Ok(explicit.clone()),
    )
}

fn parse_inferred_fn_ident(candidate: &str, source_label: &str, span: Span) -> Result<Ident> {
    parse_str::<Ident>(candidate).ok().ok_or_else(|| {
        MacroError::InvalidUsage {
            message: format!("cannot infer a valid Rust constructor name from {source_label}"),
            help: Some(r#"set an explicit `fn_name = "..."` inside `preset(...)`"#),
            span,
        }
        .into()
    })
}
