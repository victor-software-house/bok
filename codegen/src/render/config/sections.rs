//! Builds section and enum parse code.

use proc_macro2::{Ident, TokenStream};
use quote::{format_ident, quote};

use super::{EnumParserIr, FieldParserIr, SectionFieldIr, SectionIr};
use crate::{
    error::CodegenError,
    render::tokens::{parse_cfg, parse_ident, parse_path},
};

pub(super) fn emit_section_fn(sec: &SectionIr) -> Result<TokenStream, CodegenError> {
    let SectionIr {
        name,
        const_name,
        cfg_expr,
        reject_ambiguous_prefix,
        reject_serde_overlap,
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
    let serde_overlap_guard = reject_serde_overlap.then(|| {
        quote! {
            if reader.contains("serde")
                && (reader.contains("serialize") || reader.contains("deserialize"))
            {
                return Err(reader.error(
                    "cannot set `serde` alongside `serialize` or `deserialize` in the same `[enum_str]` table",
                    Some(String::from(
                        "use `serde = true`/`false` for both, or set `serialize` and `deserialize` individually",
                    )),
                ));
            }
        }
    });

    let serde_mode = if *reject_serde_overlap {
        SerdeFieldMode::ExpandBoth
    } else {
        SerdeFieldMode::Standard
    };
    let mut parse_stmts = Vec::with_capacity(fields.len());
    let mut assign_stmts = Vec::with_capacity(fields.len());
    let mut var_idents = Vec::with_capacity(fields.len());
    for entry in fields {
        let (parse_stmt, assign_stmt, var_ident) = emit_field_stmts(&sec_ident, serde_mode, entry)?;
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
            #serde_overlap_guard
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum SerdeFieldMode {
    Standard,
    ExpandBoth,
}

fn emit_field_stmts(
    sec_ident: &Ident,
    serde_mode: SerdeFieldMode,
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
        FieldParserIr::RustPath => quote! {
            let #var_ident = reader.str_map(#key, parse_rust_path)?;
        },
        FieldParserIr::PathArray => quote! {
            let #var_ident = reader.path_array(#key)?;
        },
    };
    let assign_stmt = if serde_mode == SerdeFieldMode::ExpandBoth && field == "serde" {
        quote! {
            if let Some(toggle) = #var_ident {
                config.#sec_ident.serialize = Some(toggle);
                config.#sec_ident.deserialize = Some(toggle);
            }
        }
    } else {
        match parser {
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
            FieldParserIr::RustPath => quote! {
                config.#sec_ident.#field_ident =
                    #var_ident.or_else(|| config.#sec_ident.#field_ident.take());
            },
            FieldParserIr::EnumStr { enum_fn: _ }
            | FieldParserIr::Toggle { on: _, off: _ }
            | FieldParserIr::CaseStyle => {
                quote! {
                    config.#sec_ident.#field_ident = #var_ident.or(config.#sec_ident.#field_ident);
                }
            }
        }
    };
    Ok((parse_stmt, assign_stmt, var_ident))
}

pub(super) fn emit_enum_fn(entry: &EnumParserIr<'_>) -> Result<TokenStream, CodegenError> {
    let EnumParserIr {
        schema,
        expected_prose,
    } = entry;
    let fn_ident = parse_ident(&schema.fn_name, "config enum fn")?;
    let target_path = parse_path(&schema.target, "config enum target")?;
    let arms: Vec<TokenStream> = schema
        .choices
        .iter()
        .map(|choice| {
            let key = &choice.key;
            let var_ident = parse_ident(&choice.variant, "config enum variant")?;
            Ok(quote! { #key => Ok(#target_path::#var_ident), })
        })
        .collect::<Result<_, CodegenError>>()?;
    let name = &schema.name;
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
