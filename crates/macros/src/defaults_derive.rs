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

use emit::ConstMode;
use node::{SourceFormat, parse_source};
use proc_macro2::{Span, TokenStream};
use render::emit_impls;
use resolve::resolve_struct_fields;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::token::Paren;
use syn::{
    Attribute, DeriveInput, Error, Expr, ExprClosure, Ident, LitStr, Path, Result, Token,
    Visibility, parse_quote, parse_str, parse2,
};

use crate::attr::{
    named_fields, parse_ident_lit, set_once, set_pair_once, skip_meta, unknown_option,
};
use crate::defaults::MacroDefaults;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum UnknownPolicy {
    #[default]
    Deny,
    Allow,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum DefaultImplPolicy {
    #[default]
    Emit,
    Skip,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AttrScope {
    TopLevel,
    Scoped,
}

#[derive(Default)]
pub(super) struct DefaultsStructOptions {
    pub(super) file: Option<(String, Span)>,
    pub(super) format: Option<(SourceFormat, Span)>,
    pub(super) section: Option<(String, Span)>,
    pub(super) const_mode: Option<Span>,
    pub(super) const_name: Option<(Ident, Span)>,
    pub(super) fn_name: Option<(Ident, Span)>,
    pub(super) default_impl: Option<(DefaultImplPolicy, Span)>,
    pub(super) unknown_policy: Option<(UnknownPolicy, Span)>,
    pub(super) vis: Option<(Visibility, Span)>,
    pub(super) scoped_vis: bool,
    pub(super) crate_path: Option<(Path, Span)>,
}

impl DefaultsStructOptions {
    pub(super) fn parse(attrs: &[Attribute]) -> Result<Self> {
        let mut options = Self::default();
        for attr in attrs.iter().filter(|attr| attr.path().is_ident("bok")) {
            attr.parse_nested_meta(|meta| options.apply_meta(&meta, AttrScope::TopLevel))?;
        }
        Ok(options)
    }

    pub(super) fn crate_path(&self) -> Path {
        self.crate_path.as_ref().map_or_else(
            || {
                parse_str(&MacroDefaults::get().naming.crate_path)
                    .unwrap_or_else(|_| parse_quote!(::bok))
            },
            |(path, _)| path.clone(),
        )
    }

    fn apply_meta(&mut self, meta: &ParseNestedMeta<'_>, scope: AttrScope) -> Result<()> {
        let span = meta.path.span();
        let Some(ident) = meta.path.get_ident() else {
            return Err(unknown_option(
                meta,
                "struct",
                &MacroDefaults::get().options.struct_opts,
            ));
        };
        let key = ident.to_string();
        match key.as_str() {
            "defaults" => {
                if scope == AttrScope::Scoped {
                    return Err(Error::new(
                        span,
                        "nested `#[bok(defaults(...))]` scope is not allowed inside another derive scope",
                    ));
                }
                meta.parse_nested_meta(|nested| self.apply_meta(&nested, AttrScope::Scoped))?;
            }
            "with" | "getters" | "builder" => {
                if scope == AttrScope::Scoped {
                    return Err(Error::new(
                        span,
                        format!(
                            "nested `#[bok({key}(...))]` scope is not allowed inside another derive scope"
                        ),
                    ));
                }
                meta.parse_nested_meta(|nested| validate_inactive_struct(&nested))?;
            }
            "file" => {
                let lit: LitStr = meta.value()?.parse()?;
                let text = lit.value();
                if text.is_empty() {
                    return Err(Error::new(lit.span(), "`file` must not be empty"));
                }
                set_pair_once(&mut self.file, (text, lit.span()), "file")?;
            }
            "format" => {
                let lit: LitStr = meta.value()?.parse()?;
                let parsed = SourceFormat::from_name(&lit.value(), lit.span())?;
                set_pair_once(&mut self.format, (parsed, lit.span()), "format")?;
            }
            "section" => {
                let lit: LitStr = meta.value()?.parse()?;
                let text = lit.value();
                if text.is_empty() {
                    return Err(Error::new(lit.span(), "`section` must not be empty"));
                }
                set_pair_once(&mut self.section, (text, lit.span()), "section")?;
            }
            "const_defaults" => set_once(&mut self.const_mode, span, "const_defaults")?,
            "const_name" => {
                let parsed = parse_ident_lit(meta, "const_name")?;
                set_pair_once(&mut self.const_name, (parsed, span), "const_name")?;
            }
            "fn_name" => {
                let parsed = parse_ident_lit(meta, "fn_name")?;
                set_pair_once(&mut self.fn_name, (parsed, span), "fn_name")?;
            }
            "no_default_impl" => set_pair_once(
                &mut self.default_impl,
                (DefaultImplPolicy::Skip, span),
                "no_default_impl",
            )?,
            "allow_unknown" => set_pair_once(
                &mut self.unknown_policy,
                (UnknownPolicy::Allow, span),
                "allow_unknown",
            )?,
            "vis" => {
                let vis: Visibility = meta.value()?.parse()?;
                set_pair_once(&mut self.vis, (vis, span), "vis")?;
                if scope == AttrScope::Scoped {
                    self.scoped_vis = true;
                }
            }
            "crate" => {
                let path: Path = meta.value()?.parse()?;
                set_pair_once(&mut self.crate_path, (path, span), "crate")?;
            }
            _ if MacroDefaults::get().is_known_struct_opt(&key) => skip_meta(meta)?,
            _ => {
                return Err(unknown_option(
                    meta,
                    "struct",
                    &MacroDefaults::get().options.struct_opts,
                ));
            }
        }
        Ok(())
    }
}

pub(super) enum FallbackDefault {
    TraitDefault,
    Expr(Box<Expr>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum InlineMode {
    Strict,
    WithDefault,
}

#[derive(Default)]
pub(super) struct DefaultsFieldOptions {
    pub(super) key: Option<(String, Span)>,
    pub(super) nested: Option<Span>,
    pub(super) inline: Option<(InlineMode, Span)>,
    pub(super) fallback: Option<(FallbackDefault, Span)>,
    pub(super) skip: Option<Span>,
    pub(super) custom_with: Option<(ExprClosure, Span)>,
}

impl DefaultsFieldOptions {
    pub(super) fn parse(attrs: &[Attribute]) -> Result<Self> {
        let mut options = Self::default();
        for attr in attrs.iter().filter(|attr| attr.path().is_ident("bok")) {
            attr.parse_nested_meta(|meta| options.apply_meta(&meta, AttrScope::TopLevel))?;
        }
        Ok(options)
    }

    fn apply_meta(&mut self, meta: &ParseNestedMeta<'_>, scope: AttrScope) -> Result<()> {
        let span = meta.path.span();
        let Some(ident) = meta.path.get_ident() else {
            return Err(unknown_option(
                meta,
                "field",
                &MacroDefaults::get().options.field_opts,
            ));
        };
        let key = ident.to_string();
        match key.as_str() {
            "defaults" => {
                if scope == AttrScope::Scoped {
                    return Err(Error::new(
                        span,
                        "nested `#[bok(defaults(...))]` scope is not allowed inside another derive scope",
                    ));
                }
                meta.parse_nested_meta(|nested| self.apply_meta(&nested, AttrScope::Scoped))?;
            }
            "getters" | "builder" => {
                if scope == AttrScope::Scoped {
                    return Err(Error::new(
                        span,
                        format!(
                            "nested `#[bok({key}(...))]` scope is not allowed inside another derive scope"
                        ),
                    ));
                }
                meta.parse_nested_meta(|nested| validate_inactive_field(&nested))?;
            }
            "with" => {
                if meta.input.peek(Token![=]) {
                    let closure: ExprClosure = meta.value()?.parse()?;
                    set_pair_once(&mut self.custom_with, (closure, span), "with")?;
                } else {
                    if scope == AttrScope::Scoped {
                        return Err(Error::new(
                            span,
                            "nested `#[bok(with(...))]` scope is not allowed inside another derive scope",
                        ));
                    }
                    meta.parse_nested_meta(|nested| validate_inactive_field(&nested))?;
                }
            }
            "key" => {
                let lit: LitStr = meta.value()?.parse()?;
                let text = lit.value();
                if text.is_empty() {
                    return Err(Error::new(lit.span(), "`key` must not be empty"));
                }
                set_pair_once(&mut self.key, (text, lit.span()), "key")?;
            }
            "nested" => set_once(&mut self.nested, span, "nested")?,
            "inline" => {
                let mut mode = InlineMode::Strict;
                if meta.input.peek(Paren) {
                    meta.parse_nested_meta(|nested| {
                        if nested.path.is_ident("default") {
                            mode = InlineMode::WithDefault;
                            Ok(())
                        } else {
                            Err(Error::new(
                                nested.path.span(),
                                "expected `default` inside `#[bok(inline(...))]`",
                            ))
                        }
                    })?;
                }
                set_pair_once(&mut self.inline, (mode, span), "inline")?;
            }
            "skip" => set_once(&mut self.skip, span, "skip")?,
            "default" => {
                let fallback = if meta.input.peek(Token![=]) {
                    FallbackDefault::Expr(Box::new(meta.value()?.parse()?))
                } else {
                    FallbackDefault::TraitDefault
                };
                set_pair_once(&mut self.fallback, (fallback, span), "default")?;
            }
            _ if MacroDefaults::get().is_known_field_opt(&key) => skip_meta(meta)?,
            _ => {
                return Err(unknown_option(
                    meta,
                    "field",
                    &MacroDefaults::get().options.field_opts,
                ));
            }
        }
        Ok(())
    }
}

fn validate_inactive_struct(meta: &ParseNestedMeta<'_>) -> Result<()> {
    let Some(ident) = meta.path.get_ident() else {
        return Err(unknown_option(
            meta,
            "struct",
            &MacroDefaults::get().options.struct_opts,
        ));
    };
    let key = ident.to_string();
    if matches!(key.as_str(), "with" | "getters" | "builder" | "defaults") {
        return Err(Error::new(
            meta.path.span(),
            format!("nested `#[bok({key}(...))]` scope is not allowed inside another derive scope"),
        ));
    }
    if !MacroDefaults::get().is_known_struct_opt(&key) {
        return Err(unknown_option(
            meta,
            "struct",
            &MacroDefaults::get().options.struct_opts,
        ));
    }
    skip_meta(meta)
}

fn validate_inactive_field(meta: &ParseNestedMeta<'_>) -> Result<()> {
    let Some(ident) = meta.path.get_ident() else {
        return Err(unknown_option(
            meta,
            "field",
            &MacroDefaults::get().options.field_opts,
        ));
    };
    let key = ident.to_string();
    if matches!(key.as_str(), "getters" | "builder" | "defaults")
        || (key == "with" && !meta.input.peek(Token![=]))
    {
        return Err(Error::new(
            meta.path.span(),
            format!("nested `#[bok({key}(...))]` scope is not allowed inside another derive scope"),
        ));
    }
    if !MacroDefaults::get().is_known_field_opt(&key) {
        return Err(unknown_option(
            meta,
            "field",
            &MacroDefaults::get().options.field_opts,
        ));
    }
    skip_meta(meta)
}

/// Expands `#[derive(Defaults)]` by reading the configured file relative to
/// `CARGO_MANIFEST_DIR`.
pub(crate) fn expand(input: TokenStream) -> Result<TokenStream> {
    let parsed: DeriveInput = parse2(input)?;
    let _fields = named_fields(&parsed, "Defaults")?;
    let struct_opts = DefaultsStructOptions::parse(&parsed.attrs)?;
    let (file_rel, file_span) = struct_opts.file.as_ref().ok_or_else(|| {
        Error::new(
            parsed.ident.span(),
            r#"`#[derive(Defaults)]` requires `#[bok(file = "path/to/defaults.toml")]`"#,
        )
    })?;

    let manifest_dir = env::var("CARGO_MANIFEST_DIR").map_err(|err| {
        Error::new(
            *file_span,
            format!("`CARGO_MANIFEST_DIR` is not set; cannot resolve defaults file path: {err}"),
        )
    })?;
    let abs_path = PathBuf::from(&manifest_dir).join(file_rel);
    let raw = fs::read_to_string(&abs_path).map_err(|err| {
        Error::new(
            *file_span,
            format!("cannot read defaults file `{file_rel}`: {err}"),
        )
    })?;
    let format = match struct_opts.format {
        Some((fmt, _)) => fmt,
        None => SourceFormat::detect(&abs_path, *file_span)?,
    };
    expand_from_source(&parsed, &struct_opts, file_rel, *file_span, &raw, format)
}

pub(super) fn expand_from_source(
    parsed: &DeriveInput,
    struct_opts: &DefaultsStructOptions,
    file_rel: &str,
    file_span: Span,
    raw: &str,
    format: SourceFormat,
) -> Result<TokenStream> {
    let fields = named_fields(parsed, "Defaults")?;
    let root = parse_source(raw, format, file_rel, file_span)?;
    let section = match &struct_opts.section {
        Some((path, span)) => root.lookup_dot_path(path).ok_or_else(|| {
            Error::new(*span, format!("section `{path}` not found in `{file_rel}`"))
        })?,
        None => &root,
    };
    let section_map = section.as_map().ok_or_else(|| {
        Error::new(
            file_span,
            format!("defaults target in `{file_rel}` must be a table or mapping"),
        )
    })?;

    let mode = if struct_opts.const_mode.is_some() {
        ConstMode::Const
    } else {
        ConstMode::Runtime
    };
    let crate_path = struct_opts.crate_path();
    let field_inits = resolve_struct_fields(
        &fields,
        struct_opts,
        section,
        section_map,
        file_rel,
        file_span,
        mode,
        &crate_path,
    )?;

    Ok(emit_impls(
        parsed,
        struct_opts,
        file_rel,
        mode,
        &field_inits,
    ))
}
