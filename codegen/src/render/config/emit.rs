//! `quote!` token emission for `crates/macros/src/syntax/config/generated.rs`.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use super::sections::{emit_enum_fn, emit_section_fn};
use super::{EnumParserIr, SectionIr};
use crate::error::CodegenError;
use crate::render::tokens::parse_ident;

pub(super) fn emit_config(
    root_keys: &[String],
    enums: &[EnumParserIr],
    sections: &[SectionIr],
) -> Result<TokenStream, CodegenError> {
    let section_consts: Vec<TokenStream> = sections
        .iter()
        .map(|sec| {
            let ident = parse_ident(&sec.const_name, "config section const")?;
            let keys = &sec.allowed_keys;
            Ok(quote! { const #ident: &[&str] = &[#(#keys,)*]; })
        })
        .collect::<Result<_, CodegenError>>()?;

    let apply_calls: Vec<TokenStream> = sections
        .iter()
        .map(|sec| {
            let sec_name = &sec.name;
            let fn_ident = format_ident!("apply_{sec_name}");
            quote! {
                if let Some(sub) = reader.subtable(#sec_name)? {
                    #fn_ident(&sub, config)?;
                }
            }
        })
        .collect();

    let section_fns: Vec<TokenStream> = sections
        .iter()
        .map(emit_section_fn)
        .collect::<Result<_, CodegenError>>()?;

    let enum_fns: Vec<TokenStream> = enums
        .iter()
        .map(emit_enum_fn)
        .collect::<Result<_, CodegenError>>()?;

    let entry_fns = emit_entry_fns();
    let root_and_cascade = emit_root_and_cascade_fns(&apply_calls);

    Ok(quote! {
        #![doc = " Generated `[package.metadata.bok]` and external `bok.toml` decoders."]

        use std::result::Result as StdResult;

        use proc_macro2::Span;
        use syn::{Error, Path as RustPath, Result, parse_str};
        use toml_edit::Document;

        use super::CrateConfig;
        use super::reader::{
            TableReader, find_metadata_table, find_workspace_metadata_table, is_valid_prefix,
            is_valid_suffix,
        };
        use crate::attr::{
            BoolPolicy, BuilderGetterDefault, ConstMode, DefaultImplMode, EmitToggle, GetterReturn,
            IntoPolicy, MatchMode, MutPolicy, NestedDefault, OverwritePolicy, ReceiverMode,
            ToBuilderMode, TrimMode, UnknownPolicy, WrapOptionMode,
        };
        use crate::defaults::CaseRule;
        use crate::error::{MacroError, suggest};

        const ROOT_KEYS: &[&str] = &[#(#root_keys,)*];
        #(#section_consts)*

        #entry_fns
        #root_and_cascade
        #(#section_fns)*
        #(#enum_fns)*

        fn parse_case_style(raw: &str) -> StdResult<CaseRule, String> {
            CaseRule::from_name(raw).ok_or_else(|| {
                let hint = suggest::suffix(raw, CaseRule::ALL_NAMES);
                let expected = CaseRule::ALL_NAMES.join(", ");
                format!("unknown `rename_all` case `{raw}`{hint}; expected one of: {expected}")
            })
        }

        fn parse_rust_path(raw: &str) -> StdResult<String, String> {
            parse_str::<RustPath>(raw)
                .map(|_| raw.to_owned())
                .map_err(|err| format!("invalid path `{raw}`: {err}"))
        }
    })
}

fn emit_entry_fns() -> TokenStream {
    let parse_crate_body = emit_parse_crate_body();
    quote! {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum ConfigSource {
            Manifest,
            External,
        }

        #[derive(Default)]
        struct RootSettings {
            into: Option<IntoPolicy>,
            bool_policy: Option<BoolPolicy>,
            const_mode: Option<ConstMode>,
            crate_path: Option<String>,
            copy_idents: Vec<String>,
        }

        pub(super) fn extract_external_config_path(raw_cargo: &str) -> Result<Option<String>> {
            extract_config_path(raw_cargo, find_metadata_table, "[package.metadata.bok]")
        }

        pub(super) fn extract_workspace_external_config_path(
            raw_cargo: &str,
        ) -> Result<Option<String>> {
            extract_config_path(
                raw_cargo,
                find_workspace_metadata_table,
                "[workspace.metadata.bok]",
            )
        }

        fn extract_config_path(
            raw_cargo: &str,
            finder: fn(&toml_edit::Table) -> Option<&toml_edit::Table>,
            section: &'static str,
        ) -> Result<Option<String>> {
            let Ok(doc) = Document::parse(raw_cargo.to_owned()) else {
                return Ok(None);
            };
            let Some(table) = finder(doc.as_table()) else {
                return Ok(None);
            };
            let reader = TableReader::new(table, section, Span::call_site());
            Ok(reader.relative_config_path("config")?.map(str::to_owned))
        }

        #[cfg(test)]
        pub(super) fn parse_crate_config_toml(
            raw_cargo: &str,
            external: Option<(&str, &str)>,
            cargo_label: &str,
            span: Span,
        ) -> Result<CrateConfig> {
            parse_layered_config_toml(None, None, raw_cargo, external, cargo_label, span)
        }

        pub(super) fn parse_layered_config_toml(
            workspace_cargo: Option<(&str, &str)>,
            workspace_external: Option<(&str, &str)>,
            raw_cargo: &str,
            external: Option<(&str, &str)>,
            cargo_label: &str,
            span: Span,
        ) -> Result<CrateConfig> {
            #parse_crate_body
        }
    }
}

fn emit_parse_crate_body() -> TokenStream {
    quote! {
        let mut config = CrateConfig {
            config_file: external.map(|(label, _)| label.to_owned()),
            ..CrateConfig::default()
        };

        if let Some((ws_label, ws_raw)) = workspace_cargo {
            let ws_doc = parse_toml_doc(ws_raw, ws_label, span)?;
            let ws_table = find_workspace_metadata_table(ws_doc.as_table());
            apply_scope(
                workspace_external,
                ws_table,
                "[workspace.metadata.bok]",
                span,
                &mut config,
            )?;
        }

        let cargo_doc = parse_toml_doc(raw_cargo, cargo_label, span)?;
        let crate_table = find_metadata_table(cargo_doc.as_table());
        apply_scope(
            external,
            crate_table,
            "[package.metadata.bok]",
            span,
            &mut config,
        )?;

        Ok(config)
    }
}

fn emit_root_and_cascade_fns(apply_calls: &[TokenStream]) -> TokenStream {
    let apply_scope_fn = emit_apply_scope_fn();
    quote! {
        #apply_scope_fn

        fn read_root_settings(reader: &TableReader<'_>, source: ConfigSource) -> Result<RootSettings> {
            reader.reject_unknown(ROOT_KEYS)?;
            match source {
                ConfigSource::External => {
                    if reader.non_empty_str("config")?.is_some() {
                        return Err(reader.error(
                            "external bok config must not nest another `config` path",
                            None,
                        ));
                    }
                }
                ConfigSource::Manifest => {
                    let _ = reader.relative_config_path("config")?;
                }
            }

            let into = reader.str_map("into", parse_into)?;
            let bool_policy = reader.str_map("bool", parse_bool_policy)?;
            let const_mode = reader.toggle("const", ConstMode::Const, ConstMode::Runtime)?;
            let crate_path = reader.str_map("crate", |raw| {
                parse_str::<RustPath>(raw)
                    .map(|_| raw.to_owned())
                    .map_err(|err| format!("invalid `crate` path `{raw}`: {err}"))
            })?;
            let copy_idents = reader.str_array("copy_types")?;

            Ok(RootSettings {
                into,
                bool_policy,
                const_mode,
                crate_path,
                copy_idents,
            })
        }

        fn apply_sections(reader: &TableReader<'_>, config: &mut CrateConfig) -> Result<()> {
            #(#apply_calls)*
            Ok(())
        }

        fn cascade_shared(
            into: Option<IntoPolicy>,
            bool_policy: Option<BoolPolicy>,
            const_mode: Option<ConstMode>,
            #[cfg(any(
                feature = "with",
                feature = "builder",
                feature = "defaults-toml",
                feature = "defaults-yaml"
            ))]
            config: &mut CrateConfig,
            #[cfg(not(any(
                feature = "with",
                feature = "builder",
                feature = "defaults-toml",
                feature = "defaults-yaml"
            )))]
            _config: &CrateConfig,
        ) {
            #[cfg(feature = "with")]
            {
                config.with.into = into.or(config.with.into);
                config.with.bool_policy = bool_policy.or(config.with.bool_policy);
                config.with.const_mode = const_mode.or(config.with.const_mode);
            }
            #[cfg(feature = "builder")]
            {
                config.builder.into = into.or(config.builder.into);
                config.builder.bool_policy = bool_policy.or(config.builder.bool_policy);
                config.builder.const_mode = const_mode.or(config.builder.const_mode);
            }
            #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
            {
                config.defaults.const_mode = const_mode.or(config.defaults.const_mode);
            }
            let _ = (into, bool_policy, const_mode);
        }
    }
}

fn emit_apply_scope_fn() -> TokenStream {
    quote! {
        fn parse_toml_doc(raw: &str, label: &str, span: Span) -> Result<Document<String>> {
            Document::parse(raw.to_owned()).map_err(|err| {
                Error::from(MacroError::InvalidConfig {
                    section: label.to_owned(),
                    detail: format!("failed to parse TOML: {err}"),
                    help: None,
                    span,
                })
            })
        }

        fn apply_scope(
            external: Option<(&str, &str)>,
            manifest_table: Option<&toml_edit::Table>,
            manifest_section: &'static str,
            span: Span,
            config: &mut CrateConfig,
        ) -> Result<()> {
            let ext_doc = external
                .map(|(ext_label, ext_raw)| {
                    parse_toml_doc(ext_raw, ext_label, span).map(|doc| (ext_label, doc))
                })
                .transpose()?;
            let ext_reader = ext_doc
                .as_ref()
                .map(|(label, doc)| TableReader::new(doc.as_table(), *label, span));
            let manifest_reader = manifest_table
                .map(|table| TableReader::new(table, manifest_section, span));

            let ext_root = ext_reader
                .as_ref()
                .map(|reader| read_root_settings(reader, ConfigSource::External))
                .transpose()?
                .unwrap_or_default();
            let manifest_root = manifest_reader
                .as_ref()
                .map(|reader| read_root_settings(reader, ConfigSource::Manifest))
                .transpose()?
                .unwrap_or_default();

            let merged_crate_path = manifest_root.crate_path.or(ext_root.crate_path);
            #[cfg(any(
                feature = "builder",
                feature = "enum-str",
                feature = "defaults-toml",
                feature = "defaults-yaml"
            ))]
            {
                config.crate_path = merged_crate_path.or_else(|| config.crate_path.take());
            }
            #[cfg(not(any(
                feature = "builder",
                feature = "enum-str",
                feature = "defaults-toml",
                feature = "defaults-yaml"
            )))]
            let _ = merged_crate_path;

            #[cfg(any(feature = "getter", feature = "builder"))]
            {
                config.copy_idents.extend(ext_root.copy_idents);
                config.copy_idents.extend(manifest_root.copy_idents);
            }
            #[cfg(not(any(feature = "getter", feature = "builder")))]
            let _ = (ext_root.copy_idents, manifest_root.copy_idents);

            cascade_shared(
                manifest_root.into.or(ext_root.into),
                manifest_root.bool_policy.or(ext_root.bool_policy),
                manifest_root.const_mode.or(ext_root.const_mode),
                config,
            );

            if let Some(reader) = &ext_reader {
                apply_sections(reader, config)?;
            }
            if let Some(reader) = &manifest_reader {
                apply_sections(reader, config)?;
            }
            Ok(())
        }
    }
}
