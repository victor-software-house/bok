//! Code generation for `#[derive(bok::Defaults)]`.
//!
//! Reads a TOML or YAML file at compile time and checks keys against the
//! struct. Emits pure Rust `Default` and `const` values.

mod emit;
mod node;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::{env, fs};

use emit::{ConstMode, emit_typed_expr};
use node::{ConfigNode, SourceFormat, parse_source};
use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::token::Paren;
use syn::{
    Attribute, Data, DeriveInput, Error, Expr, ExprClosure, Field, Fields, Ident, LitStr, Pat,
    PatType, Result, Token, Type, TypePath, Visibility, parse_str, parse2,
};

use crate::suggest;

const STRUCT_OPTIONS: &[&str] = &[
    "file",
    "format",
    "section",
    "const_defaults",
    "const_name",
    "fn_name",
    "no_default_impl",
    "allow_unknown",
    "vis",
    "defaults",
    "with",
    "getters",
    "builder",
    "into",
    "exact",
    "flag",
    "bool_param",
    "prefix",
    "no_prefix",
    "copy",
    "ref",
    "deref",
    "mut",
    "no_mut",
];

const FIELD_OPTIONS: &[&str] = &[
    "key",
    "nested",
    "default",
    "skip",
    "with",
    "defaults",
    "getters",
    "builder",
    "into",
    "exact",
    "flag",
    "bool_param",
    "iter",
    "iter_into",
    "rename",
    "vis",
    "copy",
    "ref",
    "deref",
    "mut",
    "no_mut",
];

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum UnknownPolicy {
    #[default]
    Deny,
    Allow,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum DefaultImplPolicy {
    #[default]
    Emit,
    Skip,
}

#[derive(Default)]
struct DefaultsStructOptions {
    file: Option<(String, Span)>,
    format: Option<(SourceFormat, Span)>,
    section: Option<(String, Span)>,
    const_mode: Option<Span>,
    const_name: Option<(Ident, Span)>,
    fn_name: Option<(Ident, Span)>,
    default_impl: Option<(DefaultImplPolicy, Span)>,
    unknown_policy: Option<(UnknownPolicy, Span)>,
    vis: Option<(Visibility, Span)>,
}

impl DefaultsStructOptions {
    fn parse(attrs: &[Attribute]) -> Result<Self> {
        let mut options = Self::default();
        for attr in attrs.iter().filter(|attr| attr.path().is_ident("bok")) {
            attr.parse_nested_meta(|meta| options.apply_meta(&meta))?;
        }
        Ok(options)
    }

    fn apply_meta(&mut self, meta: &ParseNestedMeta<'_>) -> Result<()> {
        let span = meta.path.span();
        let Some(ident) = meta.path.get_ident() else {
            return Err(unknown_option(meta, "struct", STRUCT_OPTIONS));
        };
        match ident.to_string().as_str() {
            "defaults" => meta.parse_nested_meta(|nested| self.apply_meta(&nested))?,
            "with" | "getters" | "builder" => {
                meta.parse_nested_meta(|nested| skip_meta(&nested))?;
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
                let lit: LitStr = meta.value()?.parse()?;
                let parsed: Ident = parse_str(&lit.value()).map_err(|err| {
                    Error::new(
                        lit.span(),
                        format!("`const_name` must be a valid Rust ident: {err}"),
                    )
                })?;
                set_pair_once(&mut self.const_name, (parsed, lit.span()), "const_name")?;
            }
            "fn_name" => {
                let lit: LitStr = meta.value()?.parse()?;
                let parsed: Ident = parse_str(&lit.value()).map_err(|err| {
                    Error::new(
                        lit.span(),
                        format!("`fn_name` must be a valid Rust ident: {err}"),
                    )
                })?;
                set_pair_once(&mut self.fn_name, (parsed, lit.span()), "fn_name")?;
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
            }
            "into" | "exact" | "flag" | "bool_param" | "prefix" | "no_prefix" | "copy" | "ref"
            | "deref" | "mut" | "no_mut" => skip_meta(meta)?,
            _ => return Err(unknown_option(meta, "struct", STRUCT_OPTIONS)),
        }
        Ok(())
    }
}

enum FallbackDefault {
    TraitDefault,
    Expr(Box<Expr>),
}

#[derive(Default)]
struct DefaultsFieldOptions {
    key: Option<(String, Span)>,
    nested: Option<Span>,
    fallback: Option<(FallbackDefault, Span)>,
    skip: Option<Span>,
    custom_with: Option<(ExprClosure, Span)>,
}

impl DefaultsFieldOptions {
    fn parse(attrs: &[Attribute]) -> Result<Self> {
        let mut options = Self::default();
        for attr in attrs.iter().filter(|attr| attr.path().is_ident("bok")) {
            attr.parse_nested_meta(|meta| options.apply_meta(&meta))?;
        }
        Ok(options)
    }

    fn apply_meta(&mut self, meta: &ParseNestedMeta<'_>) -> Result<()> {
        let span = meta.path.span();
        let Some(ident) = meta.path.get_ident() else {
            return Err(unknown_option(meta, "field", FIELD_OPTIONS));
        };
        match ident.to_string().as_str() {
            "defaults" => meta.parse_nested_meta(|nested| self.apply_meta(&nested))?,
            "getters" | "builder" => meta.parse_nested_meta(|nested| skip_meta(&nested))?,
            "with" => {
                if meta.input.peek(Token![=]) {
                    let closure: ExprClosure = meta.value()?.parse()?;
                    set_pair_once(&mut self.custom_with, (closure, span), "with")?;
                } else {
                    meta.parse_nested_meta(|nested| skip_meta(&nested))?;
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
            "skip" => set_once(&mut self.skip, span, "skip")?,
            "default" => {
                let fallback = if meta.input.peek(Token![=]) {
                    FallbackDefault::Expr(Box::new(meta.value()?.parse()?))
                } else {
                    FallbackDefault::TraitDefault
                };
                set_pair_once(&mut self.fallback, (fallback, span), "default")?;
            }
            "into" | "exact" | "flag" | "bool_param" | "iter" | "iter_into" | "rename" | "vis"
            | "copy" | "ref" | "deref" | "mut" | "no_mut" => skip_meta(meta)?,
            _ => return Err(unknown_option(meta, "field", FIELD_OPTIONS)),
        }
        Ok(())
    }
}

/// Expands `#[derive(Defaults)]` by reading the configured file relative to
/// `CARGO_MANIFEST_DIR`.
pub(crate) fn expand(input: TokenStream) -> Result<TokenStream> {
    let parsed: DeriveInput = parse2(input)?;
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

fn expand_from_source(
    parsed: &DeriveInput,
    struct_opts: &DefaultsStructOptions,
    file_rel: &str,
    file_span: Span,
    raw: &str,
    format: SourceFormat,
) -> Result<TokenStream> {
    let fields = named_fields(parsed)?;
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

    let mut consumed_top_keys = BTreeSet::new();
    let mut expected_top_keys = Vec::with_capacity(fields.len());
    let mut field_inits = Vec::with_capacity(fields.len());

    for field in fields {
        let Some(ident) = field.ident.as_ref() else {
            return Err(Error::new(field.span(), "expected a named struct field"));
        };
        let field_opts = DefaultsFieldOptions::parse(&field.attrs)?;
        let field_stem = raw_stem(ident);
        let key_path = field_opts
            .key
            .as_ref()
            .map_or(field_stem.as_str(), |(key, _)| key.as_str());
        let top_segment = key_path.split('.').next().unwrap_or(key_path);
        expected_top_keys.push(top_segment.to_owned());

        let init = resolve_field_init(
            field,
            ident,
            key_path,
            &field_opts,
            section,
            mode,
            &mut consumed_top_keys,
        )?;
        field_inits.push(quote! { #ident: #init });
    }

    let unknown_policy = struct_opts
        .unknown_policy
        .map_or(UnknownPolicy::Deny, |(policy, _)| policy);
    if unknown_policy == UnknownPolicy::Deny {
        let allowed_refs: Vec<&str> = expected_top_keys.iter().map(String::as_str).collect();
        for key in section_map.keys() {
            if !consumed_top_keys.contains(key) {
                let hint = suggest::suffix(key, &allowed_refs);
                let section_desc = struct_opts.section.as_ref().map_or_else(
                    || format!("`{file_rel}`"),
                    |(s, _)| format!("section `{s}` in `{file_rel}`"),
                );
                return Err(Error::new(
                    file_span,
                    format!("unknown key `{key}` in {section_desc}{hint}"),
                ));
            }
        }
    }

    Ok(emit_impls(
        parsed,
        struct_opts,
        file_rel,
        mode,
        &field_inits,
    ))
}

fn resolve_field_init(
    field: &Field,
    ident: &Ident,
    key_path: &str,
    field_opts: &DefaultsFieldOptions,
    section: &ConfigNode,
    mode: ConstMode,
    consumed_top_keys: &mut BTreeSet<String>,
) -> Result<TokenStream> {
    let top_segment = key_path.split('.').next().unwrap_or(key_path);
    if field_opts.skip.is_some() {
        return emit_fallback(field_opts, mode, field.span());
    }
    if field_opts.nested.is_some() {
        consumed_top_keys.insert(top_segment.to_owned());
        let ty = &field.ty;
        return Ok(match mode {
            ConstMode::Const => quote! { <#ty>::DEFAULTS },
            ConstMode::Runtime => quote! { <#ty as ::core::default::Default>::default() },
        });
    }

    let Some(node) = section.lookup_dot_path(key_path) else {
        if field_opts.fallback.is_some() {
            return emit_fallback(field_opts, mode, field.span());
        }
        if is_option_field(&field.ty) {
            return Ok(quote! { ::core::option::Option::None });
        }
        return Err(Error::new(
            ident.span(),
            format!("missing required defaults key `{key_path}` for field `{ident}`"),
        ));
    };

    consumed_top_keys.insert(top_segment.to_owned());
    if let Some((closure, closure_span)) = &field_opts.custom_with {
        return emit_custom_with_default(node, closure, key_path, mode, *closure_span);
    }
    emit_typed_expr(node, &field.ty, key_path, mode, ident.span())
}

fn emit_fallback(
    field_opts: &DefaultsFieldOptions,
    mode: ConstMode,
    span: Span,
) -> Result<TokenStream> {
    match &field_opts.fallback {
        Some((FallbackDefault::Expr(expr), _)) => Ok(quote! { #expr }),
        Some((FallbackDefault::TraitDefault, _)) | None => {
            if mode == ConstMode::Const {
                return Err(Error::new(
                    span,
                    "`#[bok(const_defaults)]` requires an explicit `#[bok(default = <const expr>)]` on skipped or omitted fields",
                ));
            }
            Ok(quote! { ::core::default::Default::default() })
        }
    }
}

fn emit_custom_with_default(
    node: &ConfigNode,
    closure: &ExprClosure,
    key_path: &str,
    mode: ConstMode,
    span: Span,
) -> Result<TokenStream> {
    if mode == ConstMode::Const {
        return Err(Error::new(
            span,
            "`#[bok(with = |...| ...)]` cannot be used with `#[bok(const_defaults)]`",
        ));
    }
    if closure.inputs.len() != 1 {
        return Err(Error::new(
            span,
            "`#[bok(with = |raw: Type| ...)]` on `#[derive(Defaults)]` expects exactly one typed parameter",
        ));
    }
    let Some(Pat::Type(PatType {
        ty,
        pat: _,
        attrs: _,
        colon_token: _,
    })) = closure.inputs.first()
    else {
        return Err(Error::new(
            span,
            "`#[bok(with = |raw: Type| ...)]` requires an explicit parameter type",
        ));
    };
    let raw_expr = emit_typed_expr(node, ty, key_path, mode, span)?;
    Ok(quote! { ::core::convert::identity(#closure)(#raw_expr) })
}

fn emit_impls(
    parsed: &DeriveInput,
    struct_opts: &DefaultsStructOptions,
    file_rel: &str,
    mode: ConstMode,
    field_inits: &[TokenStream],
) -> TokenStream {
    let name = &parsed.ident;
    let vis = struct_opts.vis.as_ref().map_or(&parsed.vis, |(vis, _)| vis);
    let (impl_generics, ty_generics, where_clause) = parsed.generics.split_for_impl();

    let include_bytes_ident = Ident::new("include_bytes", Span::call_site());
    let concat_ident = Ident::new("concat", Span::call_site());
    let env_ident = Ident::new("env", Span::call_site());
    let dep_track = quote! {
        const _: &[u8] = ::core::#include_bytes_ident!(
            ::core::#concat_ident!(::core::#env_ident!("CARGO_MANIFEST_DIR"), "/", #file_rel)
        );
    };

    let const_name = struct_opts.const_name.as_ref().map_or_else(
        || Ident::new("DEFAULTS", Span::call_site()),
        |(id, _)| id.clone(),
    );
    let fn_name = struct_opts.fn_name.as_ref().map_or_else(
        || Ident::new("defaults", Span::call_site()),
        |(id, _)| id.clone(),
    );
    let default_impl_policy = struct_opts
        .default_impl
        .map_or(DefaultImplPolicy::Emit, |(policy, _)| policy);

    let const_block = if mode == ConstMode::Const {
        let const_doc = format!(" Compile-time defaults loaded from `{file_rel}`.");
        let fn_doc = format!(" Returns compile-time defaults loaded from `{file_rel}`.");
        quote! {
            impl #impl_generics #name #ty_generics #where_clause {
                #[doc = #const_doc]
                #vis const #const_name: Self = Self {
                    #(#field_inits,)*
                };

                #[doc = #fn_doc]
                #[must_use]
                #vis const fn #fn_name() -> Self {
                    Self::#const_name
                }
            }
        }
    } else if default_impl_policy == DefaultImplPolicy::Skip {
        let fn_doc = format!(" Returns defaults loaded from `{file_rel}`.");
        quote! {
            impl #impl_generics #name #ty_generics #where_clause {
                #[doc = #fn_doc]
                #[must_use]
                #vis fn #fn_name() -> Self {
                    Self {
                        #(#field_inits,)*
                    }
                }
            }
        }
    } else {
        TokenStream::new()
    };

    let default_impl = match (default_impl_policy, mode) {
        (DefaultImplPolicy::Emit, ConstMode::Const) => quote! {
            impl #impl_generics ::core::default::Default for #name #ty_generics #where_clause {
                fn default() -> Self {
                    Self::#const_name
                }
            }
        },
        (DefaultImplPolicy::Emit, ConstMode::Runtime) => quote! {
            impl #impl_generics ::core::default::Default for #name #ty_generics #where_clause {
                fn default() -> Self {
                    Self {
                        #(#field_inits,)*
                    }
                }
            }
        },
        (DefaultImplPolicy::Skip, _) => TokenStream::new(),
    };

    quote! {
        const _: () = {
            #dep_track
        };
        #const_block
        #default_impl
    }
}

fn named_fields(input: &DeriveInput) -> Result<Vec<&Field>> {
    match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(named) => Ok(named.named.iter().collect()),
            Fields::Unnamed(_) => Err(Error::new(
                input.ident.span(),
                "`#[derive(Defaults)]` requires a struct with named fields; tuple structs are not supported",
            )),
            Fields::Unit => Err(Error::new(
                input.ident.span(),
                "`#[derive(Defaults)]` requires a struct with named fields; unit structs have no fields",
            )),
        },
        Data::Enum(_) => Err(Error::new(
            input.ident.span(),
            "`#[derive(Defaults)]` only supports structs with named fields, not enums",
        )),
        Data::Union(_) => Err(Error::new(
            input.ident.span(),
            "`#[derive(Defaults)]` only supports structs with named fields, not unions",
        )),
    }
}

fn is_option_field(ty: &Type) -> bool {
    let Type::Path(TypePath {
        qself: None,
        path,
        attrs: _,
    }) = ty
    else {
        return false;
    };
    path.segments
        .last()
        .is_some_and(|segment| segment.ident == "Option")
}

fn raw_stem(ident: &Ident) -> String {
    let text = ident.to_string();
    text.strip_prefix("r#").unwrap_or(&text).to_owned()
}

fn skip_meta(meta: &ParseNestedMeta<'_>) -> Result<()> {
    if meta.input.peek(Token![=]) {
        let _: Expr = meta.value()?.parse()?;
    } else if meta.input.peek(Paren) {
        meta.parse_nested_meta(|nested| skip_meta(&nested))?;
    }
    Ok(())
}

fn set_once(slot: &mut Option<Span>, span: Span, group: &str) -> Result<()> {
    if slot.is_some() {
        return Err(Error::new(
            span,
            format!("duplicate `#[bok({group})]` option"),
        ));
    }
    *slot = Some(span);
    Ok(())
}

fn set_pair_once<T>(slot: &mut Option<(T, Span)>, next: (T, Span), group: &str) -> Result<()> {
    if slot.is_some() {
        return Err(Error::new(
            next.1,
            format!("duplicate `#[bok({group})]` option"),
        ));
    }
    *slot = Some(next);
    Ok(())
}

fn unknown_option(meta: &ParseNestedMeta<'_>, target: &str, allowed: &[&str]) -> Error {
    let name = meta
        .path
        .get_ident()
        .map_or_else(|| "option".to_owned(), Ident::to_string);
    let hint = suggest::suffix(&name, allowed);
    Error::new(
        meta.path.span(),
        format!("unknown `#[bok({name})]` option on {target}{hint}"),
    )
}
