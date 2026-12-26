//! Option parsing for `#[bok::builder(...)]` and `#[builder(...)]`.

use proc_macro2::{Span, TokenStream};
use syn::meta::{self, ParseNestedMeta};
use syn::parse::Parser;
use syn::spanned::Spanned;
use syn::{Attribute, Error, Ident, LitStr, Meta, Path, Result, parse_str};

use crate::attr::{
    BoolPolicy, IntoPolicy, PrefixPolicy, StructOptions, set_once, unknown_option, validate_prefix,
};
use crate::defaults::MacroDefaults;

#[derive(Default)]
struct FnBuilderSpans {
    into: Option<Span>,
    bool_policy: Option<Span>,
    prefix: Option<Span>,
    builder_name: Option<Span>,
    state_mod: Option<Span>,
    start_fn: Option<Span>,
    finish_fn: Option<Span>,
    overwritable: Option<Span>,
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
        "into" => {
            set_once(&mut spans.into, span, "into/exact")?;
            opts.into = IntoPolicy::Into;
            Ok(())
        }
        "exact" => {
            set_once(&mut spans.into, span, "into/exact")?;
            opts.into = IntoPolicy::Exact;
            Ok(())
        }
        "flag" => {
            set_once(&mut spans.bool_policy, span, "flag/bool_param")?;
            opts.bool_policy = BoolPolicy::Flag;
            Ok(())
        }
        "bool_param" => {
            set_once(&mut spans.bool_policy, span, "flag/bool_param")?;
            opts.bool_policy = BoolPolicy::Param;
            Ok(())
        }
        "prefix" => {
            set_once(&mut spans.prefix, span, "prefix/no_prefix")?;
            let lit: LitStr = meta.value()?.parse()?;
            let text = lit.value();
            validate_prefix(&text, lit.span())?;
            opts.prefix =
                if text.is_empty() { PrefixPolicy::None } else { PrefixPolicy::Custom(text) };
            Ok(())
        }
        "no_prefix" => {
            set_once(&mut spans.prefix, span, "prefix/no_prefix")?;
            opts.prefix = PrefixPolicy::None;
            Ok(())
        }
        "builder_name" => {
            set_once(&mut spans.builder_name, span, "builder_name")?;
            opts.builder_name = Some(parse_ident_lit(meta, "builder_name")?);
            Ok(())
        }
        "state_mod" => {
            set_once(&mut spans.state_mod, span, "state_mod")?;
            opts.state_mod = Some(parse_ident_lit(meta, "state_mod")?);
            Ok(())
        }
        "start_fn" => {
            set_once(&mut spans.start_fn, span, "start_fn")?;
            opts.start_fn = Some(parse_ident_lit(meta, "start_fn")?);
            Ok(())
        }
        "finish_fn" => {
            set_once(&mut spans.finish_fn, span, "finish_fn")?;
            opts.finish_fn = Some(parse_ident_lit(meta, "finish_fn")?);
            Ok(())
        }
        "overwritable" => {
            set_once(&mut spans.overwritable, span, "overwritable")?;
            opts.overwritable = true;
            Ok(())
        }
        "vis" => {
            set_once(&mut spans.vis, span, "vis")?;
            opts.vis = Some(meta.value()?.parse()?);
            Ok(())
        }
        "crate" => {
            set_once(&mut spans.crate_path, span, "crate")?;
            let path: Path = meta.value()?.parse()?;
            opts.crate_path = Some(path);
            Ok(())
        }
        "to_builder_fn" | "no_to_builder" => Err(Error::new(
            span,
            "`to_builder_fn` and `no_to_builder` only apply to `#[derive(bok::Builder)]` on structs",
        )),
        _ => Err(unknown_option(meta, "builder", known)),
    }
}

fn parse_ident_lit(meta: &ParseNestedMeta<'_>, name: &str) -> Result<Ident> {
    let lit: LitStr = meta.value()?.parse()?;
    parse_str(&lit.value()).map_err(|err| {
        Error::new(
            lit.span(),
            format!("`{name}` must be a valid Rust identifier: {err}"),
        )
    })
}
