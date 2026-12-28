//! `quote!` token emission for `crates/macros/src/syntax/config/generated.rs`.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};

use super::{EnumParserIr, FieldParserIr, SectionFieldIr, SectionIr};
use crate::error::CodegenError;
use crate::render::tokens::{parse_cfg, parse_ident, parse_path};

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
        use syn::{Path as RustPath, Result, parse_str};
        use toml_edit::Document;

        use super::CrateConfig;
        use super::reader::{TableReader, find_metadata_table, is_valid_prefix, is_valid_suffix};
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
            let Ok(doc) = Document::parse(raw_cargo.to_owned()) else {
                return Ok(None);
            };
            let Some(table) = find_metadata_table(doc.as_table()) else {
                return Ok(None);
            };
            let reader = TableReader::new(table, "[package.metadata.bok]", Span::call_site());
            Ok(reader.relative_config_path("config")?.map(str::to_owned))
        }

        pub(super) fn parse_crate_config_toml(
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
        let ext_doc = external
            .map(|(ext_label, ext_raw)| {
                Document::parse(ext_raw.to_owned())
                    .map(|doc| (ext_label, doc))
                    .map_err(|err| {
                        syn::Error::from(MacroError::InvalidConfig {
                            section: ext_label.to_owned(),
                            detail: format!("failed to parse TOML: {err}"),
                            help: None,
                            span,
                        })
                    })
            })
            .transpose()?;

        let cargo_doc = Document::parse(raw_cargo.to_owned()).map_err(|err| {
            MacroError::InvalidConfig {
                section: cargo_label.to_owned(),
                detail: format!("failed to parse TOML: {err}"),
                help: None,
                span,
            }
        })?;

        let ext_reader = ext_doc
            .as_ref()
            .map(|(label, doc)| TableReader::new(doc.as_table(), *label, span));
        let manifest_reader = find_metadata_table(cargo_doc.as_table())
            .map(|table| TableReader::new(table, "[package.metadata.bok]", span));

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

        let mut config = CrateConfig {
            config_file: ext_doc.as_ref().map(|(label, _)| (*label).to_owned()),
            ..CrateConfig::default()
        };

        let merged_crate_path = manifest_root.crate_path.or(ext_root.crate_path);
        #[cfg(any(
            feature = "builder",
            feature = "enum-str",
            feature = "defaults-toml",
            feature = "defaults-yaml"
        ))]
        {
            config.crate_path = merged_crate_path;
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
            &mut config,
        );

        if let Some(reader) = &ext_reader {
            apply_sections(reader, &mut config)?;
        }
        if let Some(reader) = &manifest_reader {
            apply_sections(reader, &mut config)?;
        }

        Ok(config)
    }
}

fn emit_root_and_cascade_fns(apply_calls: &[TokenStream]) -> TokenStream {
    quote! {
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
                config.with.into = into;
                config.with.bool_policy = bool_policy;
                config.with.const_mode = const_mode;
            }
            #[cfg(feature = "builder")]
            {
                config.builder.into = into;
                config.builder.bool_policy = bool_policy;
                config.builder.const_mode = const_mode;
            }
            #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
            {
                config.defaults.const_mode = const_mode;
            }
            let _ = (into, bool_policy, const_mode);
        }
    }
}

fn emit_section_fn(sec: &SectionIr) -> Result<TokenStream, CodegenError> {
    let SectionIr {
        name,
        const_name,
        cfg_expr,
        reject_ambiguous_prefix,
        allowed_keys: _,
        fields,
    } = sec;
    let sec_ident = parse_ident(name, "config section name")?;
    let fn_ident = format_ident!("apply_{sec_ident}");
    let const_ident = parse_ident(const_name, "config section const")?;
    let cfg_meta = parse_cfg(cfg_expr, name)?;

    let ambiguous_guard = reject_ambiguous_prefix.then(|| {
        quote! {
            if reader.contains("prefix") || reader.contains("no_prefix") {
                return Err(reader.error(
                    "ambiguous `prefix`/`no_prefix` in builder config",
                    Some(String::from(
                        "use explicit `setter_prefix`/`no_setter_prefix` or `getter_prefix`/`no_getter_prefix`",
                    )),
                ));
            }
        }
    });

    let mut parse_stmts = Vec::with_capacity(fields.len());
    let mut assign_stmts = Vec::with_capacity(fields.len());
    let mut var_idents = Vec::with_capacity(fields.len());
    for entry in fields {
        let (parse_stmt, assign_stmt, var_ident) = emit_field_stmts(&sec_ident, entry)?;
        parse_stmts.push(parse_stmt);
        assign_stmts.push(assign_stmt);
        var_idents.push(var_ident);
    }

    Ok(quote! {
        fn #fn_ident(
            reader: &TableReader<'_>,
            #[cfg(#cfg_meta)] config: &mut CrateConfig,
            #[cfg(not(#cfg_meta))] _config: &CrateConfig,
        ) -> Result<()> {
            #ambiguous_guard
            reader.reject_unknown(#const_ident)?;
            #(#parse_stmts)*
            #[cfg(#cfg_meta)]
            {
                #(#assign_stmts)*
            }
            #[cfg(not(#cfg_meta))]
            let _ = (#(#var_idents,)*);
            Ok(())
        }
    })
}

fn emit_field_stmts(
    sec_ident: &Ident,
    SectionFieldIr {
        key,
        parser,
        field,
        var_name,
    }: &SectionFieldIr,
) -> Result<(TokenStream, TokenStream, Ident), CodegenError> {
    let var_ident = parse_ident(var_name, "config local variable")?;
    let field_ident = parse_ident(field, "config field")?;

    let parse_stmt = match parser {
        FieldParserIr::PrefixPair { no_key } => quote! {
            let #var_ident = reader.affix_pair(#key, #no_key, is_valid_prefix)?;
        },
        FieldParserIr::SuffixPair { no_key } => quote! {
            let #var_ident = reader.affix_pair(#key, #no_key, is_valid_suffix)?;
        },
        FieldParserIr::EnumStr { enum_fn } => {
            let enum_fn_ident = parse_ident(enum_fn, "config enum fn")?;
            quote! { let #var_ident = reader.str_map(#key, #enum_fn_ident)?; }
        }
        FieldParserIr::Toggle { on, off } => {
            let on_path = parse_path(on, "config toggle on")?;
            let off_path = parse_path(off, "config toggle off")?;
            quote! { let #var_ident = reader.toggle(#key, #on_path, #off_path)?; }
        }
        FieldParserIr::CaseStyle => quote! {
            let #var_ident = reader.str_map(#key, parse_case_style)?;
        },
        FieldParserIr::PathArray => quote! {
            let #var_ident = reader.path_array(#key)?;
        },
    };
    let assign_stmt = match parser {
        FieldParserIr::PrefixPair { no_key: _ } | FieldParserIr::SuffixPair { no_key: _ } => {
            quote! {
                if let Some(policy) = #var_ident {
                    config.#sec_ident.#field_ident = policy;
                }
            }
        }
        FieldParserIr::PathArray => quote! {
            if let Some(paths) = #var_ident {
                config.#sec_ident.#field_ident = paths;
            }
        },
        FieldParserIr::EnumStr { enum_fn: _ }
        | FieldParserIr::Toggle { on: _, off: _ }
        | FieldParserIr::CaseStyle => {
            quote! {
                config.#sec_ident.#field_ident = #var_ident.or(config.#sec_ident.#field_ident);
            }
        }
    };
    Ok((parse_stmt, assign_stmt, var_ident))
}

fn emit_enum_fn(entry: &EnumParserIr) -> Result<TokenStream, CodegenError> {
    let EnumParserIr {
        name,
        fn_name,
        target,
        choices,
        expected_prose,
    } = entry;
    let fn_ident = parse_ident(fn_name, "config enum fn")?;
    let target_path = parse_path(target, "config enum target")?;
    let arms: Vec<TokenStream> = choices
        .iter()
        .map(|(key, variant)| {
            let var_ident = parse_ident(variant, "config enum variant")?;
            Ok(quote! { #key => Ok(#target_path::#var_ident), })
        })
        .collect::<Result<_, CodegenError>>()?;
    let err_fmt = format!("invalid `{name}` value `{{other}}`; expected {expected_prose}");

    Ok(quote! {
        fn #fn_ident(raw: &str) -> StdResult<#target_path, String> {
            match raw {
                #(#arms)*
                other => Err(format!(#err_fmt)),
            }
        }
    })
}
