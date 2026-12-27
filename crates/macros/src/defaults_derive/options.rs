//! Struct and field attribute parsing for `#[derive(bok::Defaults)]`.

use proc_macro2::Span;
use syn::{
    Attribute, DeriveInput, ExprClosure, Ident, Path as RustPath, Result, Visibility, parse_quote,
    parse_str,
};

use super::node::SourceFormat;
use super::presets::{PresetEntry, resolve_multi_presets};
use super::render::RuntimeFnPolicy;
use crate::attr::atoms::{
    CommonAtom, ConstAtom, DefaultImplAtom, DefaultsClause, FieldSelectionAtom,
};
use crate::attr::field_grammar::{DefaultsFieldAttr, FieldAttr};
use crate::attr::struct_grammar::{DefaultsStructAttr, StructAttr};
use crate::attr::{
    AttrSlot, ConstMode, DefaultFallback, DefaultImplMode, FieldMarkState, FieldSelection,
    InlineMode, UnknownPolicy, parse_bok_attrs,
};
use crate::config::CrateConfig;
use crate::defaults::naming;
use crate::error::MacroError;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum VisOrigin {
    #[default]
    TopLevel,
    Scoped,
}

#[derive(Default)]
pub(super) struct DefaultsOptions {
    pub(super) file: AttrSlot<String>,
    pub(super) format: AttrSlot<SourceFormat>,
    pub(super) section: AttrSlot<String>,
    const_mode: AttrSlot<ConstMode>,
    pub(super) const_name: AttrSlot<Ident>,
    pub(super) fn_name: AttrSlot<Ident>,
    pub(super) default_impl: AttrSlot<DefaultImplMode>,
    unknown_policy: AttrSlot<UnknownPolicy>,
    pub(super) vis: AttrSlot<Visibility>,
    vis_origin: VisOrigin,
    crate_path: AttrSlot<RustPath>,
    selection: AttrSlot<FieldSelection>,
    pub(super) presets: Vec<PresetEntry>,
}

pub(super) struct ResolvedPreset {
    pub(super) file_rel: String,
    pub(super) file_span: Span,
    pub(super) format: Option<SourceFormat>,
    pub(super) section: Option<(String, Span)>,
    pub(super) const_mode: ConstMode,
    pub(super) const_name: Ident,
    pub(super) fn_name: Ident,
    pub(super) runtime_fn: RuntimeFnPolicy,
    pub(super) default_impl: DefaultImplMode,
    pub(super) unknown_policy: UnknownPolicy,
    pub(super) vis: Visibility,
}

pub(super) struct DefaultsPlan {
    pub(super) crate_path: RustPath,
    pub(super) selection: FieldSelection,
    pub(super) presets: Vec<ResolvedPreset>,
}

pub(super) fn apply_defaults_clause(
    clause: DefaultsClause,
    file: &mut AttrSlot<String>,
    format: &mut AttrSlot<SourceFormat>,
    section: &mut AttrSlot<String>,
    const_name: &mut AttrSlot<Ident>,
    fn_name: &mut AttrSlot<Ident>,
    unknown_policy: &mut AttrSlot<UnknownPolicy>,
) -> Result<()> {
    match clause {
        DefaultsClause::File(path, span) => file.set(path, span, "file"),
        DefaultsClause::Format(raw, span) => {
            let parsed = SourceFormat::from_name(&raw, span)?;
            format.set(parsed, span, "format")
        }
        DefaultsClause::Section(name, span) => section.set(name, span, "section"),
        DefaultsClause::ConstName(ident, span) => const_name.set(ident, span, "const_name"),
        DefaultsClause::FnName(ident, span) => fn_name.set(ident, span, "fn_name"),
        DefaultsClause::Unknown(policy, span) => {
            unknown_policy.set(policy, span, "allow_unknown/deny_unknown")
        }
    }
}

impl DefaultsOptions {
    pub(super) fn parse(attrs: &[Attribute]) -> Result<Self> {
        let mut opts = Self::default();
        for attr in parse_bok_attrs::<StructAttr>(attrs)? {
            opts.apply_top_level(attr)?;
        }
        Ok(opts)
    }

    fn apply_scoped(&mut self, clauses: Vec<DefaultsStructAttr>) -> Result<()> {
        for clause in clauses {
            match clause {
                DefaultsStructAttr::Common(CommonAtom::Vis(val, span)) => {
                    self.vis.set(val, span, "vis")?;
                    self.vis_origin = VisOrigin::Scoped;
                }
                DefaultsStructAttr::Common(CommonAtom::Crate(path, span)) => {
                    self.crate_path.set(path, span, "crate")?;
                }
                DefaultsStructAttr::Selection(FieldSelectionAtom(sel, span)) => {
                    self.selection.set(sel, span, "only/except")?;
                }
                DefaultsStructAttr::Const(ConstAtom(mode, span)) => {
                    self.const_mode.set(mode, span, "const/no_const")?;
                }
                DefaultsStructAttr::DefaultImpl(DefaultImplAtom(mode, span)) => {
                    self.default_impl.set(mode, span, "default/no_default")?;
                }
                DefaultsStructAttr::Setting(setting) => apply_defaults_clause(
                    setting,
                    &mut self.file,
                    &mut self.format,
                    &mut self.section,
                    &mut self.const_name,
                    &mut self.fn_name,
                    &mut self.unknown_policy,
                )?,
                DefaultsStructAttr::Preset(preset_clauses, span) => {
                    self.presets
                        .push(PresetEntry::from_clauses(preset_clauses, span)?);
                }
            }
        }
        Ok(())
    }

    fn apply_top_level(&mut self, attr: StructAttr) -> Result<()> {
        match attr {
            StructAttr::Common(CommonAtom::Vis(val, span)) => self.vis.set(val, span, "vis"),
            StructAttr::Common(CommonAtom::Crate(path, span)) => {
                self.crate_path.set(path, span, "crate")
            }
            StructAttr::Const(ConstAtom(mode, span)) => {
                self.const_mode.set(mode, span, "const/no_const")
            }
            StructAttr::DefaultImpl(DefaultImplAtom(mode, span)) => {
                self.default_impl.set(mode, span, "default/no_default")
            }
            StructAttr::Defaults(clause) => apply_defaults_clause(
                clause,
                &mut self.file,
                &mut self.format,
                &mut self.section,
                &mut self.const_name,
                &mut self.fn_name,
                &mut self.unknown_policy,
            ),
            StructAttr::DefaultsScope(clauses) => self.apply_scoped(clauses),
            #[cfg(any(feature = "with", feature = "builder"))]
            StructAttr::Input(_) | StructAttr::Bool(_) | StructAttr::On(_) => Ok(()),
            #[cfg(feature = "with")]
            StructAttr::Nested(_) | StructAttr::WithScope(_) => Ok(()),
            #[cfg(feature = "getter")]
            StructAttr::View(_) | StructAttr::Mut(_) | StructAttr::GetterScope(_) => Ok(()),
            #[cfg(feature = "builder")]
            StructAttr::Naming(_)
            | StructAttr::ToBuilder(_)
            | StructAttr::Overwrite(_)
            | StructAttr::Derive(_)
            | StructAttr::BuilderScope(_) => Ok(()),
            #[cfg(feature = "partial")]
            StructAttr::PartialScope(_) => Ok(()),
            #[cfg(not(all(
                feature = "with",
                feature = "getter",
                feature = "builder",
                feature = "partial",
                any(feature = "defaults-toml", feature = "defaults-yaml")
            )))]
            StructAttr::Inactive => Ok(()),
        }
    }

    pub(super) fn into_plan(
        self,
        parsed: &DeriveInput,
        config: &CrateConfig,
    ) -> Result<DefaultsPlan> {
        let crate_path = self
            .crate_path
            .get()
            .cloned()
            .or_else(|| config.parsed_crate_path())
            .unwrap_or_else(|| {
                parse_str(naming::CRATE_PATH).unwrap_or_else(|_| parse_quote!(::bok))
            });
        let selection = self.selection.get().cloned().unwrap_or_default();
        let base_const = self
            .const_mode
            .unwrap_or(config.defaults.const_mode.unwrap_or_default());
        let base_unknown = self
            .unknown_policy
            .unwrap_or(config.defaults.unknown_policy.unwrap_or_default());
        let base_vis = self.vis.get().unwrap_or(&parsed.vis);

        if self.presets.is_empty() {
            let (file_rel, file_span) =
                self.file.pair().ok_or_else(|| MacroError::InvalidUsage {
                    message: String::from(
                        r#"`#[derive(Defaults)]` requires `#[bok(file = "path/to/defaults.toml")]`"#,
                    ),
                    help: None,
                    span: parsed.ident.span(),
                })?;
            let default_impl = self.default_impl.unwrap_or(
                config
                    .defaults
                    .default_impl
                    .unwrap_or(DefaultImplMode::Emit),
            );
            let runtime_fn = if default_impl == DefaultImplMode::Omit
                || self.fn_name.is_set()
                || self.vis_origin == VisOrigin::Scoped
            {
                RuntimeFnPolicy::Emit
            } else {
                RuntimeFnPolicy::Omit
            };
            let const_name = self
                .const_name
                .get()
                .cloned()
                .unwrap_or_else(|| Ident::new(naming::DEFAULTS_CONST, Span::call_site()));
            let fn_name = self
                .fn_name
                .get()
                .cloned()
                .unwrap_or_else(|| Ident::new(naming::DEFAULTS_FN, Span::call_site()));

            return Ok(DefaultsPlan {
                crate_path,
                selection,
                presets: vec![ResolvedPreset {
                    file_rel: file_rel.clone(),
                    file_span,
                    format: self.format.copied(),
                    section: self.section.pair().map(|(s, sp)| (s.clone(), sp)),
                    const_mode: base_const,
                    const_name,
                    fn_name,
                    runtime_fn,
                    default_impl,
                    unknown_policy: base_unknown,
                    vis: base_vis.clone(),
                }],
            });
        }

        resolve_multi_presets(
            &self,
            parsed,
            crate_path,
            selection,
            base_const,
            base_unknown,
        )
    }
}

#[derive(Default)]
pub(super) struct DefaultsFieldOptions {
    pub(super) mark: FieldMarkState,
    pub(super) key: AttrSlot<String>,
    pub(super) nested: AttrSlot<()>,
    pub(super) inline: AttrSlot<InlineMode>,
    pub(super) fallback: AttrSlot<DefaultFallback>,
    pub(super) skip: AttrSlot<()>,
    pub(super) map_closure: AttrSlot<ExprClosure>,
}

impl DefaultsFieldOptions {
    pub(super) fn mark_state(&self) -> FieldMarkState {
        FieldMarkState {
            skip_span: self.skip.span(),
            ..self.mark
        }
    }

    pub(super) fn parse(attrs: &[Attribute]) -> Result<Self> {
        let mut options = Self::default();
        for attr in parse_bok_attrs::<FieldAttr>(attrs)? {
            match attr {
                FieldAttr::Key(name, span) => options.key.set(name, span, "key")?,
                FieldAttr::Nested(span) => options.nested.set_flag(span, "nested")?,
                FieldAttr::Inline(mode, span) => options.inline.set(mode, span, "inline")?,
                FieldAttr::Default(fb, span) => options.fallback.set(fb, span, "default")?,
                FieldAttr::Map(closure, span) => options.map_closure.set(*closure, span, "map")?,
                FieldAttr::DefaultsScope(clauses, span) => {
                    options.mark.record_scope(&clauses, span);
                    for clause in clauses {
                        match clause {
                            DefaultsFieldAttr::Key(name, s) => options.key.set(name, s, "key")?,
                            DefaultsFieldAttr::Nested(s) => {
                                options.nested.set_flag(s, "nested")?;
                            }
                            DefaultsFieldAttr::Inline(mode, s) => {
                                options.inline.set(mode, s, "inline")?;
                            }
                            DefaultsFieldAttr::Default(fb, s) => {
                                options.fallback.set(fb, s, "default")?;
                            }
                            DefaultsFieldAttr::Skip(s) => options.skip.set_flag(s, "skip")?,
                            DefaultsFieldAttr::Map(closure, s) => {
                                options.map_closure.set(*closure, s, "map")?;
                            }
                        }
                    }
                }
                #[cfg(any(feature = "with", feature = "builder"))]
                FieldAttr::Input(_)
                | FieldAttr::Bool(_)
                | FieldAttr::Iter(_)
                | FieldAttr::TryInto(_)
                | FieldAttr::FromStr(_)
                | FieldAttr::Clone(_)
                | FieldAttr::Each(_) => {}
                #[cfg(feature = "with")]
                FieldAttr::NoNested(_) | FieldAttr::WithScope(_, _) => {}
                #[cfg(feature = "getter")]
                FieldAttr::View(_) | FieldAttr::Mut(_) | FieldAttr::GetterScope(_, _) => {}
                #[cfg(feature = "builder")]
                FieldAttr::Overwrite(_)
                | FieldAttr::DirectField(_, _)
                | FieldAttr::StartFn(_)
                | FieldAttr::Required(_)
                | FieldAttr::BuilderScope(_, _) => {}
                #[cfg(feature = "partial")]
                FieldAttr::PartialScope(_, _) => {}
                #[cfg(not(all(
                    feature = "with",
                    feature = "getter",
                    feature = "builder",
                    feature = "partial",
                    any(feature = "defaults-toml", feature = "defaults-yaml")
                )))]
                FieldAttr::Inactive => {}
            }
        }
        Ok(options)
    }
}
