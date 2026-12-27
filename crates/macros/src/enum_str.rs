//! Code generation for `#[derive(bok::EnumStr)]`.

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::iter;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::spanned::Spanned;
use syn::{
    Attribute, Data, DeriveInput, Error, Fields, Ident, LitStr, Path, Result, Variant, Visibility,
    parse_quote, parse_str, parse2,
};

use crate::attr::{combine_error, deprecated_attrs, set_once, unknown_option};
use crate::case::{capitalize, split_words};
use crate::defaults::MacroDefaults;
use crate::suggest;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum CaseRule {
    #[default]
    Kebab,
    Snake,
    ScreamingSnake,
    ScreamingKebab,
    Camel,
    Pascal,
    Lower,
    Upper,
}

impl CaseRule {
    fn parse(raw: &str, span: Span) -> Result<Self> {
        match raw {
            "kebab-case" => Ok(Self::Kebab),
            "snake_case" => Ok(Self::Snake),
            "SCREAMING_SNAKE_CASE" => Ok(Self::ScreamingSnake),
            "SCREAMING-KEBAB-CASE" => Ok(Self::ScreamingKebab),
            "camelCase" => Ok(Self::Camel),
            "PascalCase" => Ok(Self::Pascal),
            "lowercase" => Ok(Self::Lower),
            "UPPERCASE" => Ok(Self::Upper),
            _ => {
                let styles = &MacroDefaults::get().options.case_styles;
                let hint = suggest::suffix(raw, styles);
                let expected = styles.join(", ");
                Err(Error::new(
                    span,
                    format!("unknown `rename_all` case `{raw}`{hint}; expected one of: {expected}"),
                ))
            }
        }
    }

    fn format(self, ident: &Ident) -> String {
        let text = ident.to_string();
        let words = split_words(text.trim_prefix("r#"));
        match self {
            Self::Kebab => words.join("-"),
            Self::Snake => words.join("_"),
            Self::ScreamingSnake => words.join("_").to_ascii_uppercase(),
            Self::ScreamingKebab => words.join("-").to_ascii_uppercase(),
            Self::Lower => words.concat(),
            Self::Upper => words.concat().to_ascii_uppercase(),
            Self::Pascal => words.iter().map(|word| capitalize(word)).collect(),
            Self::Camel => {
                let mut iter = words.iter();
                let Some(first) = iter.next() else {
                    return String::new();
                };
                let mut out = first.clone();
                for word in iter {
                    out.push_str(&capitalize(word));
                }
                out
            }
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum MatchMode {
    #[default]
    Sensitive,
    Insensitive,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum ReceiverMode {
    #[default]
    Ref,
    Copy,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum EmitToggle {
    #[default]
    Emit,
    Skip,
}

struct EnumOptions {
    rename_all: CaseRule,
    match_mode: MatchMode,
    receiver_mode: ReceiverMode,
    display: EmitToggle,
    from_str: EmitToggle,
    vis: Option<Visibility>,
    crate_path: Path,
}

impl Default for EnumOptions {
    fn default() -> Self {
        let crate_path = parse_str(&MacroDefaults::get().naming.crate_path)
            .unwrap_or_else(|_| parse_quote!(::bok));
        Self {
            rename_all: CaseRule::default(),
            match_mode: MatchMode::default(),
            receiver_mode: ReceiverMode::default(),
            display: EmitToggle::default(),
            from_str: EmitToggle::default(),
            vis: None,
            crate_path,
        }
    }
}

impl EnumOptions {
    fn parse(attrs: &[Attribute]) -> Result<Self> {
        let mut options = Self::default();
        let mut rename_all_span: Option<Span> = None;
        let mut case_span: Option<Span> = None;
        let mut copy_span: Option<Span> = None;
        let mut display_span: Option<Span> = None;
        let mut from_str_span: Option<Span> = None;
        let mut vis_span: Option<Span> = None;
        let mut crate_span: Option<Span> = None;
        let allowed = &MacroDefaults::get().options.enum_opts;

        for attr in attrs.iter().filter(|attr| attr.path().is_ident("bok")) {
            attr.parse_nested_meta(|meta| {
                let span = meta.path.span();
                let Some(ident) = meta.path.get_ident() else {
                    return Err(unknown_option(&meta, "enum", allowed));
                };
                match ident.to_string().as_str() {
                    "rename_all" => {
                        set_once(&mut rename_all_span, span, "rename_all")?;
                        let lit: LitStr = meta.value()?.parse()?;
                        options.rename_all = CaseRule::parse(&lit.value(), lit.span())?;
                    }
                    "case_insensitive" => {
                        set_once(&mut case_span, span, "case_insensitive")?;
                        options.match_mode = MatchMode::Insensitive;
                    }
                    "copy" => {
                        set_once(&mut copy_span, span, "copy")?;
                        options.receiver_mode = ReceiverMode::Copy;
                    }
                    "no_display" => {
                        set_once(&mut display_span, span, "no_display")?;
                        options.display = EmitToggle::Skip;
                    }
                    "no_from_str" => {
                        set_once(&mut from_str_span, span, "no_from_str")?;
                        options.from_str = EmitToggle::Skip;
                    }
                    "vis" => {
                        set_once(&mut vis_span, span, "vis")?;
                        options.vis = Some(meta.value()?.parse()?);
                    }
                    "crate" => {
                        set_once(&mut crate_span, span, "crate")?;
                        options.crate_path = meta.value()?.parse()?;
                    }
                    _ => return Err(unknown_option(&meta, "enum", allowed)),
                }
                Ok(())
            })?;
        }
        Ok(options)
    }
}

#[derive(Default)]
struct VariantOptions {
    rename: Option<(String, Span)>,
    aliases: Vec<(String, Span)>,
}

impl VariantOptions {
    fn parse(attrs: &[Attribute]) -> Result<Self> {
        let mut options = Self::default();
        let allowed = &MacroDefaults::get().options.variant_opts;
        for attr in attrs.iter().filter(|attr| attr.path().is_ident("bok")) {
            attr.parse_nested_meta(|meta| {
                let span = meta.path.span();
                let Some(ident) = meta.path.get_ident() else {
                    return Err(unknown_option(&meta, "variant", allowed));
                };
                match ident.to_string().as_str() {
                    "rename" => {
                        if options.rename.is_some() {
                            return Err(Error::new(span, "duplicate `#[bok(rename)]` option"));
                        }
                        let lit: LitStr = meta.value()?.parse()?;
                        let text = lit.value();
                        if text.is_empty() {
                            return Err(Error::new(lit.span(), "`rename` must not be empty"));
                        }
                        options.rename = Some((text, lit.span()));
                    }
                    "alias" => {
                        let lit: LitStr = meta.value()?.parse()?;
                        let text = lit.value();
                        if text.is_empty() {
                            return Err(Error::new(lit.span(), "`alias` must not be empty"));
                        }
                        options.aliases.push((text, lit.span()));
                    }
                    _ => return Err(unknown_option(&meta, "variant", allowed)),
                }
                Ok(())
            })?;
        }
        Ok(options)
    }
}

struct ParsedVariant<'a> {
    ident: &'a Ident,
    canonical: String,
    aliases: Vec<String>,
}

/// Expands `#[derive(EnumStr)]` for a unit-only enum.
pub(crate) fn expand(input: TokenStream) -> Result<TokenStream> {
    let parsed: DeriveInput = parse2(input)?;
    let options = EnumOptions::parse(&parsed.attrs)?;
    if !parsed.generics.params.is_empty() {
        return Err(Error::new(
            parsed.generics.span(),
            "`#[derive(EnumStr)]` does not support generic enums",
        ));
    }

    let variants = unit_variants(&parsed, &options)?;
    let vis = options.vis.as_ref().unwrap_or(&parsed.vis);
    let name = &parsed.ident;
    let deprecated = deprecated_attrs(&parsed.attrs);

    let inherent = emit_inherent(name, vis, options.receiver_mode, &variants, &deprecated);
    let as_ref_body = match options.receiver_mode {
        ReceiverMode::Ref => quote! { Self::as_str(self) },
        ReceiverMode::Copy => quote! { Self::as_str(*self) },
    };
    let as_ref = quote! {
        #(#deprecated)*
        impl ::core::convert::AsRef<str> for #name {
            fn as_ref(&self) -> &str {
                #as_ref_body
            }
        }
    };
    let display = match options.display {
        EmitToggle::Emit => quote! {
            #(#deprecated)*
            impl ::core::fmt::Display for #name {
                fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    ::core::fmt::Formatter::write_str(f, #as_ref_body)
                }
            }
        },
        EmitToggle::Skip => TokenStream::new(),
    };
    let from_str = match options.from_str {
        EmitToggle::Emit => emit_from_str(name, &options, &variants, &deprecated),
        EmitToggle::Skip => TokenStream::new(),
    };

    Ok(quote! {
        #inherent
        #as_ref
        #display
        #from_str
    })
}

fn unit_variants<'a>(
    input: &'a DeriveInput,
    options: &EnumOptions,
) -> Result<Vec<ParsedVariant<'a>>> {
    let Data::Enum(data) = &input.data else {
        return Err(Error::new(
            input.ident.span(),
            "`#[derive(EnumStr)]` only supports enums with unit variants",
        ));
    };

    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    let mut out = Vec::with_capacity(data.variants.len());
    let mut errors: Option<Error> = None;
    for variant in &data.variants {
        match parse_variant(variant, options, &mut seen) {
            Ok(parsed) => out.push(parsed),
            Err(err) => combine_error(&mut errors, err),
        }
    }
    if let Some(err) = errors {
        return Err(err);
    }
    Ok(out)
}

fn parse_variant<'a>(
    variant: &'a Variant,
    options: &EnumOptions,
    seen: &mut BTreeMap<String, String>,
) -> Result<ParsedVariant<'a>> {
    match &variant.fields {
        Fields::Unit => {}
        Fields::Named(_) | Fields::Unnamed(_) => {
            return Err(Error::new(
                variant.fields.span(),
                "`#[derive(EnumStr)]` only supports unit variants without fields",
            ));
        }
    }

    let variant_opts = VariantOptions::parse(&variant.attrs)?;
    let (canonical, canonical_span) = variant_opts.rename.unwrap_or_else(|| {
        (
            options.rename_all.format(&variant.ident),
            variant.ident.span(),
        )
    });
    register_token(seen, &canonical, canonical_span, options.match_mode)?;

    let mut aliases = Vec::with_capacity(variant_opts.aliases.len());
    for (alias, span) in variant_opts.aliases {
        register_token(seen, &alias, span, options.match_mode)?;
        aliases.push(alias);
    }

    Ok(ParsedVariant {
        ident: &variant.ident,
        canonical,
        aliases,
    })
}

fn register_token(
    seen: &mut BTreeMap<String, String>,
    token: &str,
    span: Span,
    mode: MatchMode,
) -> Result<()> {
    let key = match mode {
        MatchMode::Sensitive => token.to_owned(),
        MatchMode::Insensitive => token.to_ascii_lowercase(),
    };
    if let Some(previous) = seen.get(&key) {
        return Err(Error::new(
            span,
            format!("duplicate enum string `{token}` (conflicts with `{previous}`)"),
        ));
    }
    seen.insert(key, token.to_owned());
    Ok(())
}

fn emit_inherent(
    name: &Ident,
    vis: &Visibility,
    receiver_mode: ReceiverMode,
    variants: &[ParsedVariant<'_>],
    deprecated: &[Attribute],
) -> TokenStream {
    let variant_idents: Vec<&Ident> = variants.iter().map(|variant| variant.ident).collect();
    let canonical_names: Vec<&str> = variants
        .iter()
        .map(|variant| variant.canonical.as_str())
        .collect();
    let as_str_arms = variants.iter().map(|variant| {
        let ident = variant.ident;
        let canonical = variant.canonical.as_str();
        quote! { Self::#ident => #canonical }
    });
    let as_str_fn = match receiver_mode {
        ReceiverMode::Ref => quote! {
            /// Returns the canonical string name of this variant.
            #[must_use]
            #vis const fn as_str(&self) -> &'static str {
                match *self {
                    #(#as_str_arms,)*
                }
            }
        },
        ReceiverMode::Copy => quote! {
            /// Returns the canonical string name of this variant.
            #[must_use]
            #vis const fn as_str(self) -> &'static str {
                match self {
                    #(#as_str_arms,)*
                }
            }
        },
    };
    let variants_doc = format!(" All variants of `{name}` in declaration order.");
    let names_doc = format!(" Canonical string names of every `{name}` variant.");

    quote! {
        #(#deprecated)*
        impl #name {
            #[doc = #variants_doc]
            #vis const VARIANTS: &'static [Self] = &[#(Self::#variant_idents),*];

            #[doc = #names_doc]
            #vis const NAMES: &'static [&'static str] = &[#(#canonical_names),*];

            #as_str_fn
        }
    }
}

fn emit_from_str(
    name: &Ident,
    options: &EnumOptions,
    variants: &[ParsedVariant<'_>],
    deprecated: &[Attribute],
) -> TokenStream {
    let crate_path = &options.crate_path;
    let sensitivity = match options.match_mode {
        MatchMode::Sensitive => quote! { #crate_path::CaseSensitivity::Sensitive },
        MatchMode::Insensitive => quote! { #crate_path::CaseSensitivity::Insensitive },
    };
    let err_expr = quote! {
        #crate_path::ParseEnumError::for_input(
            ::core::stringify!(#name),
            input,
            Self::NAMES,
            #sensitivity,
        )
    };

    let body = if variants.is_empty() {
        quote! { ::core::result::Result::Err(#err_expr) }
    } else {
        match options.match_mode {
            MatchMode::Sensitive => {
                let arms = variants.iter().map(|variant| {
                    let ident = variant.ident;
                    let tokens = iter::once(variant.canonical.as_str())
                        .chain(variant.aliases.iter().map(String::as_str));
                    quote! { #(#tokens)|* => ::core::result::Result::Ok(Self::#ident) }
                });
                quote! {
                    match input {
                        #(#arms,)*
                        _ => ::core::result::Result::Err(#err_expr),
                    }
                }
            }
            MatchMode::Insensitive => {
                let checks = variants.iter().map(|variant| {
                    let ident = variant.ident;
                    let conds = iter::once(variant.canonical.as_str())
                        .chain(variant.aliases.iter().map(String::as_str))
                        .map(|token| {
                            quote! { ::core::primitive::str::eq_ignore_ascii_case(input, #token) }
                        });
                    quote! {
                        if #(#conds)||* {
                            return ::core::result::Result::Ok(Self::#ident);
                        }
                    }
                });
                quote! {
                    #(#checks)*
                    ::core::result::Result::Err(#err_expr)
                }
            }
        }
    };

    quote! {
        #(#deprecated)*
        impl ::core::str::FromStr for #name {
            type Err = #crate_path::ParseEnumError;

            fn from_str(input: &str) -> ::core::result::Result<Self, Self::Err> {
                #body
            }
        }
    }
}
