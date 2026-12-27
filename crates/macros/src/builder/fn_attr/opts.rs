//! Option parsing for `#[bok::builder(...)]` and `#[builder(...)]`.

use proc_macro2::{Span, TokenStream};
use syn::meta::{self, ParseNestedMeta};
use syn::parse::Parser;
use syn::spanned::Spanned;
use syn::{Attribute, Error, LitStr, Meta, Path, Result, parenthesized};

use crate::attr::{
    BoolPolicy, BoolSetterPolicy, BuilderGetterDefault, ConstMode, IntoPolicy, OverwritePolicy,
    PrefixPolicy, StructOptions, parse_derive_list, parse_ident_lit, parse_into_future, set_once,
    unknown_option, validate_prefix,
};
use crate::defaults::MacroDefaults;
use crate::type_pattern::parse_on_rule;

#[derive(Default)]
struct FnBuilderSpans {
    into: Option<Span>,
    bool_policy: Option<Span>,
    no_bool_setter: Option<Span>,
    prefix: Option<Span>,
    builder_name: Option<Span>,
    state_mod: Option<Span>,
    start_fn: Option<Span>,
    finish_fn: Option<Span>,
    overwritable: Option<Span>,
    builder_getter: Option<Span>,
    const_fn: Option<Span>,
    into_future: Option<Span>,
    vis: Option<Span>,
    crate_path: Option<Span>,
}

/// Parses attribute arguments from `#[bok::builder(...)]`.
pub(crate) fn parse_fn_builder_opts(tokens: TokenStream) -> Result<StructOptions> {
    if tokens.is_empty() {
        return Ok(StructOptions::default());
    }
    let mut opts = StructOptions::default();
    let mut spans = FnBuilderSpans::default();
    let parser = meta::parser(|meta| apply_fn_meta(&mut opts, &meta, &mut spans));
    parser.parse2(tokens)?;
    Ok(opts)
}

/// Rejects per-method naming options placed on an `impl` block.
pub(crate) fn reject_impl_block_naming_opts(opts: &StructOptions) -> Result<()> {
    for (name, ident) in [
        ("builder_name", opts.builder_name.as_ref()),
        ("state_mod", opts.state_mod.as_ref()),
        ("start_fn", opts.start_fn.as_ref()),
    ] {
        if let Some(id) = ident {
            return Err(Error::new(
                id.span(),
                format!(
                    "`{name}` must be set on individual `#[builder(...)]` methods, not on the `impl` block"
                ),
            ));
        }
    }
    Ok(())
}

/// Parses method-level `#[builder(...)]` options on top of `base`.
pub(crate) fn parse_method_attr_opts(
    attr: &Attribute,
    base: &StructOptions,
) -> Result<StructOptions> {
    let mut opts = base.clone();
    let mut spans = FnBuilderSpans::default();
    match &attr.meta {
        Meta::Path(_) => Ok(opts),
        Meta::List(_) => {
            attr.parse_nested_meta(|meta| apply_fn_meta(&mut opts, &meta, &mut spans))?;
            Ok(opts)
        }
        Meta::NameValue(_) => Err(Error::new(
            attr.span(),
            "expected `#[builder]` or `#[builder(...)]`",
        )),
    }
}

fn apply_fn_meta(
    opts: &mut StructOptions,
    meta: &ParseNestedMeta<'_>,
    spans: &mut FnBuilderSpans,
) -> Result<()> {
    let span = meta.path.span();
    let known = &MacroDefaults::get().options.fn_builder_opts;
    let Some(ident) = meta.path.get_ident() else {
        return Err(unknown_option(meta, "builder", known));
    };
    match ident.to_string().as_str() {
        "into" | "exact" | "flag" | "bool_param" | "no_bool_setter" | "prefix" | "no_prefix" => {
            apply_fn_policy(opts, ident.to_string().as_str(), meta, span, spans)
        }
        "builder_name" | "state_mod" | "start_fn" | "finish_fn" | "vis" | "crate" => {
            apply_fn_naming(opts, ident.to_string().as_str(), meta, span, spans)
        }
        "overwritable" => {
            set_once(&mut spans.overwritable, span, "overwritable")?;
            opts.overwrite = OverwritePolicy::Overwritable;
            Ok(())
        }
        "on" => {
            let content;
            parenthesized!(content in meta.input);
            opts.on_rules.push(parse_on_rule(&content)?);
            Ok(())
        }
        "getter" => {
            set_once(&mut spans.builder_getter, span, "getter/no_getter")?;
            opts.builder_getter = BuilderGetterDefault::Enabled;
            Ok(())
        }
        "no_getter" => {
            set_once(&mut spans.builder_getter, span, "getter/no_getter")?;
            opts.builder_getter = BuilderGetterDefault::Disabled;
            Ok(())
        }
        "derive" => parse_derive_list(meta, &mut opts.builder_derives),
        "const" | "const_fn" => {
            set_once(&mut spans.const_fn, span, "const/const_fn")?;
            opts.const_mode = ConstMode::Const;
            Ok(())
        }
        "into_future" => {
            set_once(&mut spans.into_future, span, "into_future")?;
            opts.into_future = Some(parse_into_future(meta)?);
            Ok(())
        }
        "to_builder_fn" | "no_to_builder" => Err(Error::new(
            span,
            "`to_builder_fn` and `no_to_builder` only apply to `#[derive(bok::Builder)]` on structs",
        )),
        _ => Err(unknown_option(meta, "builder", known)),
    }
}

fn apply_fn_policy(
    opts: &mut StructOptions,
    key: &str,
    meta: &ParseNestedMeta<'_>,
    span: Span,
    spans: &mut FnBuilderSpans,
) -> Result<()> {
    match key {
        "into" => {
            set_once(&mut spans.into, span, "into/exact")?;
            opts.into = IntoPolicy::Into;
        }
        "exact" => {
            set_once(&mut spans.into, span, "into/exact")?;
            opts.into = IntoPolicy::Exact;
        }
        "flag" => {
            set_once(&mut spans.bool_policy, span, "flag/bool_param")?;
            opts.bool_policy = BoolPolicy::Flag;
        }
        "bool_param" => {
            set_once(&mut spans.bool_policy, span, "flag/bool_param")?;
            opts.bool_policy = BoolPolicy::Param;
        }
        "no_bool_setter" => {
            set_once(&mut spans.no_bool_setter, span, "no_bool_setter")?;
            opts.bool_setter = BoolSetterPolicy::Omit;
        }
        "prefix" => {
            set_once(&mut spans.prefix, span, "prefix/no_prefix")?;
            let lit: LitStr = meta.value()?.parse()?;
            let text = lit.value();
            validate_prefix(&text, lit.span())?;
            opts.prefix =
                if text.is_empty() { PrefixPolicy::None } else { PrefixPolicy::Custom(text) };
        }
        _ => {
            set_once(&mut spans.prefix, span, "prefix/no_prefix")?;
            opts.prefix = PrefixPolicy::None;
        }
    }
    Ok(())
}

fn apply_fn_naming(
    opts: &mut StructOptions,
    key: &str,
    meta: &ParseNestedMeta<'_>,
    span: Span,
    spans: &mut FnBuilderSpans,
) -> Result<()> {
    match key {
        "builder_name" => {
            set_once(&mut spans.builder_name, span, "builder_name")?;
            opts.builder_name = Some(parse_ident_lit(meta, "builder_name")?);
        }
        "state_mod" => {
            set_once(&mut spans.state_mod, span, "state_mod")?;
            opts.state_mod = Some(parse_ident_lit(meta, "state_mod")?);
        }
        "start_fn" => {
            set_once(&mut spans.start_fn, span, "start_fn")?;
            opts.start_fn = Some(parse_ident_lit(meta, "start_fn")?);
        }
        "finish_fn" => {
            set_once(&mut spans.finish_fn, span, "finish_fn")?;
            opts.finish_fn = Some(parse_ident_lit(meta, "finish_fn")?);
        }
        "vis" => {
            set_once(&mut spans.vis, span, "vis")?;
            opts.vis = Some(meta.value()?.parse()?);
        }
        _ => {
            set_once(&mut spans.crate_path, span, "crate")?;
            let path: Path = meta.value()?.parse()?;
            opts.crate_path = Some(path);
        }
    }
    Ok(())
}
