//! Code generation for `#[derive(bok::Defaults)]`.
//!
//! Reads a TOML or YAML file at compile time and checks keys against the
//! struct. Emits pure Rust `Default` and `const` values.

mod emit;
mod emit_inline;
mod emit_scalar;
mod node;
mod render;
mod resolve;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::{env, fs};

use node::{SourceFormat, parse_source};
use proc_macro2::{Span, TokenStream};
use render::emit_impls;
use resolve::resolve_struct_fields;
use syn::{
    Attribute, DeriveInput, ExprClosure, Ident, Path as RustPath, Result, Visibility, parse_quote,
    parse_str, parse2,
};

use crate::attr::atoms::{CommonAtom, ConstAtom, DefaultImplAtom, DefaultsClause};
use crate::attr::field_grammar::{DefaultsFieldAttr, FieldAttr};
use crate::attr::struct_grammar::{DefaultsStructAttr, StructAttr};
use crate::attr::{
    AttrSlot, ConstMode, DefaultFallback, DefaultImplMode, InlineMode, UnknownPolicy, named_fields,
    parse_bok_attrs,
};
use crate::config::CrateConfig;
use crate::defaults::naming;
use crate::error::MacroError;

#[derive(Clone, Copy, PartialEq, Eq)]
enum VisOrigin {
    TopLevel,
    Scoped,
}

pub(super) struct DefaultsStructOptions {
    pub(super) file: AttrSlot<String>,
    pub(super) format: AttrSlot<SourceFormat>,
    pub(super) section: AttrSlot<String>,
    pub(super) const_mode: ConstMode,
    pub(super) const_name: AttrSlot<Ident>,
    pub(super) fn_name: AttrSlot<Ident>,
    pub(super) default_impl: DefaultImplMode,
    pub(super) unknown_policy: UnknownPolicy,
    pub(super) vis: AttrSlot<Visibility>,
    vis_origin: VisOrigin,
    pub(super) crate_path: RustPath,
}

#[derive(Default)]
struct DefaultsStructSlots {
    file: AttrSlot<String>,
    format: AttrSlot<SourceFormat>,
    section: AttrSlot<String>,
    const_mode: AttrSlot<ConstMode>,
    const_name: AttrSlot<Ident>,
    fn_name: AttrSlot<Ident>,
    default_impl: AttrSlot<DefaultImplMode>,
    unknown_policy: AttrSlot<UnknownPolicy>,
    vis: AttrSlot<Visibility>,
    vis_origin: Option<VisOrigin>,
    crate_path: AttrSlot<RustPath>,
}

impl DefaultsStructSlots {
    fn apply_clause(&mut self, clause: DefaultsClause) -> Result<()> {
        match clause {
            DefaultsClause::File(path, span) => self.file.set(path, span, "file"),
            DefaultsClause::Format(raw, span) => {
                let parsed = SourceFormat::from_name(&raw, span)?;
                self.format.set(parsed, span, "format")
            }
            DefaultsClause::Section(name, span) => self.section.set(name, span, "section"),
            DefaultsClause::ConstName(ident, span) => {
                self.const_name.set(ident, span, "const_name")
            }
            DefaultsClause::FnName(ident, span) => self.fn_name.set(ident, span, "fn_name"),
            DefaultsClause::Unknown(policy, span) => {
                self.unknown_policy
                    .set(policy, span, "allow_unknown/deny_unknown")
            }
        }
    }

    fn apply_scoped(&mut self, clauses: Vec<DefaultsStructAttr>) -> Result<()> {
        for clause in clauses {
            match clause {
                DefaultsStructAttr::Common(CommonAtom::Vis(val, span)) => {
                    self.vis.set(val, span, "vis")?;
                    self.vis_origin = Some(VisOrigin::Scoped);
                }
                DefaultsStructAttr::Common(CommonAtom::Crate(path, span)) => {
                    self.crate_path.set(path, span, "crate")?;
                }
                DefaultsStructAttr::Const(ConstAtom(mode, span)) => {
                    self.const_mode.set(mode, span, "const/no_const")?;
                }
                DefaultsStructAttr::DefaultImpl(DefaultImplAtom(mode, span)) => {
                    self.default_impl.set(mode, span, "default/no_default")?;
                }
                DefaultsStructAttr::Setting(setting) => self.apply_clause(setting)?,
            }
        }
        Ok(())
    }
}

impl DefaultsStructOptions {
    pub(super) fn parse(attrs: &[Attribute], config: &CrateConfig) -> Result<Self> {
        let mut slots = DefaultsStructSlots::default();
        for attr in parse_bok_attrs::<StructAttr>(attrs)? {
            match attr {
                StructAttr::Common(CommonAtom::Vis(val, span)) => {
                    slots.vis.set(val, span, "vis")?;
                }
                StructAttr::Common(CommonAtom::Crate(path, span)) => {
                    slots.crate_path.set(path, span, "crate")?;
                }
                StructAttr::Const(ConstAtom(mode, span)) => {
                    slots.const_mode.set(mode, span, "const/no_const")?;
                }
                StructAttr::DefaultImpl(DefaultImplAtom(mode, span)) => {
                    slots.default_impl.set(mode, span, "default/no_default")?;
                }
                StructAttr::Defaults(clause) => slots.apply_clause(clause)?,
                StructAttr::DefaultsScope(clauses) => slots.apply_scoped(clauses)?,
                #[cfg(any(feature = "with", feature = "builder"))]
                StructAttr::Input(_) | StructAttr::Bool(_) | StructAttr::On(_) => {}
                #[cfg(feature = "with")]
                StructAttr::Nested(_) | StructAttr::WithScope(_) => {}
                #[cfg(feature = "getters")]
                StructAttr::View(_) | StructAttr::Mut(_) | StructAttr::GettersScope(_) => {}
                #[cfg(feature = "builder")]
                StructAttr::Naming(_)
                | StructAttr::ToBuilder(_)
                | StructAttr::Overwrite(_)
                | StructAttr::Getter(_)
                | StructAttr::Derive(_)
                | StructAttr::BuilderScope(_) => {}
                #[cfg(feature = "partial")]
                StructAttr::PartialScope(_) => {}
                #[cfg(not(all(
                    feature = "with",
                    feature = "getters",
                    feature = "builder",
                    feature = "partial",
                    any(feature = "defaults-toml", feature = "defaults-yaml")
                )))]
                StructAttr::Inactive => {}
            }
        }

        let crate_path = slots
            .crate_path
            .get()
            .cloned()
            .or_else(|| config.parsed_crate_path())
            .unwrap_or_else(|| {
                parse_str(naming::CRATE_PATH).unwrap_or_else(|_| parse_quote!(::bok))
            });

        Ok(Self {
            file: slots.file,
            format: slots.format,
            section: slots.section,
            const_mode: slots
                .const_mode
                .unwrap_or(config.defaults.const_mode.unwrap_or_default()),
            const_name: slots.const_name,
            fn_name: slots.fn_name,
            default_impl: slots.default_impl.unwrap_or(
                config
                    .defaults
                    .default_impl
                    .unwrap_or(DefaultImplMode::Emit),
            ),
            unknown_policy: slots
                .unknown_policy
                .unwrap_or(config.defaults.unknown_policy.unwrap_or_default()),
            vis: slots.vis,
            vis_origin: slots.vis_origin.unwrap_or(VisOrigin::TopLevel),
            crate_path,
        })
    }

    pub(super) fn is_scoped_vis(&self) -> bool {
        self.vis_origin == VisOrigin::Scoped
    }
}

#[derive(Default)]
pub(super) struct DefaultsFieldOptions {
    pub(super) key: AttrSlot<String>,
    pub(super) nested: AttrSlot<()>,
    pub(super) inline: AttrSlot<InlineMode>,
    pub(super) fallback: AttrSlot<DefaultFallback>,
    pub(super) skip: AttrSlot<()>,
    pub(super) map_closure: AttrSlot<ExprClosure>,
}

impl DefaultsFieldOptions {
    pub(super) fn parse(attrs: &[Attribute]) -> Result<Self> {
        let mut options = Self::default();
        for attr in parse_bok_attrs::<FieldAttr>(attrs)? {
            match attr {
                FieldAttr::Key(name, span) => options.key.set(name, span, "key")?,
                FieldAttr::Nested(span) => options.nested.set_flag(span, "nested")?,
                FieldAttr::Inline(mode, span) => options.inline.set(mode, span, "inline")?,
                FieldAttr::Default(fb, span) => options.fallback.set(fb, span, "default")?,
                FieldAttr::Skip(span) => options.skip.set_flag(span, "skip")?,
                FieldAttr::Map(closure, span) => options.map_closure.set(*closure, span, "map")?,
                FieldAttr::DefaultsScope(clauses) => {
                    for clause in clauses {
                        match clause {
                            DefaultsFieldAttr::Key(name, span) => {
                                options.key.set(name, span, "key")?;
                            }
                            DefaultsFieldAttr::Nested(span) => {
                                options.nested.set_flag(span, "nested")?;
                            }
                            DefaultsFieldAttr::Inline(mode, span) => {
                                options.inline.set(mode, span, "inline")?;
                            }
                            DefaultsFieldAttr::Default(fb, span) => {
                                options.fallback.set(fb, span, "default")?;
                            }
                            DefaultsFieldAttr::Skip(span) => options.skip.set_flag(span, "skip")?,
                            DefaultsFieldAttr::Map(closure, span) => {
                                options.map_closure.set(*closure, span, "map")?;
                            }
                        }
                    }
                }
                #[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
                FieldAttr::Rename(_, _) => {}
                #[cfg(any(
                    feature = "with",
                    feature = "getters",
                    feature = "builder",
                    feature = "partial"
                ))]
                FieldAttr::Vis(_, _) => {}
                #[cfg(any(feature = "with", feature = "builder"))]
                FieldAttr::Input(_)
                | FieldAttr::Bool(_)
                | FieldAttr::Iter(_)
                | FieldAttr::TryInto(_)
                | FieldAttr::FromStr(_)
                | FieldAttr::Clone(_)
                | FieldAttr::Each(_) => {}
                #[cfg(feature = "with")]
                FieldAttr::NoNested(_) | FieldAttr::WithScope(_) => {}
                #[cfg(feature = "getters")]
                FieldAttr::View(_) | FieldAttr::Mut(_) | FieldAttr::GettersScope(_) => {}
                #[cfg(feature = "builder")]
                FieldAttr::Overwrite(_)
                | FieldAttr::DirectField(_, _)
                | FieldAttr::StartFn(_)
                | FieldAttr::Required(_)
                | FieldAttr::Getter(_)
                | FieldAttr::BuilderScope(_) => {}
                #[cfg(feature = "partial")]
                FieldAttr::PartialScope(_) => {}
                #[cfg(not(all(
                    feature = "with",
                    feature = "getters",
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

/// Expands `#[derive(Defaults)]` by reading the configured file relative to
/// `CARGO_MANIFEST_DIR`.
pub(crate) fn expand(input: TokenStream) -> Result<TokenStream> {
    let parsed: DeriveInput = parse2(input)?;
    let _fields = named_fields(&parsed, "Defaults")?;
    let config = CrateConfig::for_current_crate(parsed.ident.span())?;
    let struct_opts = DefaultsStructOptions::parse(&parsed.attrs, &config)?;
    let (file_rel, file_span) =
        struct_opts
            .file
            .pair()
            .ok_or_else(|| MacroError::InvalidUsage {
                message: String::from(
                    r#"`#[derive(Defaults)]` requires `#[bok(file = "path/to/defaults.toml")]`"#,
                ),
                help: None,
                span: parsed.ident.span(),
            })?;

    let manifest_dir = env::var("CARGO_MANIFEST_DIR").map_err(|err| MacroError::InvalidUsage {
        message: format!(
            "`CARGO_MANIFEST_DIR` is not set; cannot resolve defaults file path: {err}"
        ),
        help: None,
        span: file_span,
    })?;
    let abs_path = PathBuf::from(&manifest_dir).join(file_rel);
    let raw = fs::read_to_string(&abs_path).map_err(|err| MacroError::InvalidUsage {
        message: format!("cannot read defaults file `{file_rel}`: {err}"),
        help: None,
        span: file_span,
    })?;
    let format = match struct_opts.format.copied() {
        Some(fmt) => fmt,
        None => SourceFormat::detect(&abs_path, file_span)?,
    };
    expand_from_source(
        &parsed,
        &struct_opts,
        &config,
        file_rel,
        file_span,
        &raw,
        format,
    )
}

pub(super) fn expand_from_source(
    parsed: &DeriveInput,
    struct_opts: &DefaultsStructOptions,
    config: &CrateConfig,
    file_rel: &str,
    file_span: Span,
    raw: &str,
    format: SourceFormat,
) -> Result<TokenStream> {
    let fields = named_fields(parsed, "Defaults")?;
    let root = parse_source(raw, format, file_rel, file_span)?;
    let section = match struct_opts.section.pair() {
        Some((path, span)) => {
            root.lookup_dot_path(path)
                .ok_or_else(|| MacroError::InvalidUsage {
                    message: format!("section `{path}` not found in `{file_rel}`"),
                    help: None,
                    span,
                })?
        }
        None => &root,
    };
    let section_map = section.as_map().ok_or_else(|| MacroError::InvalidUsage {
        message: format!("defaults target in `{file_rel}` must be a table or mapping"),
        help: None,
        span: file_span,
    })?;

    let field_inits = resolve_struct_fields(
        &fields,
        struct_opts,
        section,
        section_map,
        file_rel,
        file_span,
    )?;

    Ok(emit_impls(
        parsed,
        struct_opts,
        config,
        file_rel,
        &field_inits,
    ))
}
