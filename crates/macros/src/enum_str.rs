//! Code generation for `#[derive(bok::EnumStr)]`.

mod emit;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::spanned::Spanned;
use syn::{
    Attribute, Data, DeriveInput, Error, Fields, Ident, Path as RustPath, Result, Type, Variant,
    Visibility, parse_quote, parse_str,
};

use self::emit::{emit_deserialize, emit_from_str, emit_inherent, emit_serialize};
use crate::attr::atoms::{
    CommonAtom, DeserializeAtom, DisplayAtom, FromStrAtom, MatchAtom, ReceiverAtom, SerdeAtom,
    SerializeAtom, TrimAtom,
};
use crate::attr::enum_grammar::{EnumAttr, VariantAttr};
use crate::attr::{
    AttrSlot, EmitToggle, MatchMode, ReceiverMode, TrimMode, deprecated_attrs,
    expect_deprecated_attr, parse_bok_attrs,
};
use crate::case::{capitalize, split_words};
use crate::config::CrateConfig;
use crate::defaults::{CaseRule, naming};
use crate::error::{MacroError, combine_error, suggest};

fn parse_case_rule(raw: &str, span: Span) -> Result<CaseRule> {
    CaseRule::from_name(raw).ok_or_else(|| {
        let hint = suggest::suffix(raw, CaseRule::ALL_NAMES);
        let expected = CaseRule::ALL_NAMES.join(", ");
        MacroError::InvalidUsage {
            message: format!(
                "unknown `rename_all` case `{raw}`{hint}; expected one of: {expected}"
            ),
            help: None,
            span,
        }
        .into()
    })
}

fn format_variant_name(rule: CaseRule, ident: &Ident) -> String {
    let text = ident.to_string();
    let words = split_words(text.trim_prefix("r#"));
    match rule {
        CaseRule::Kebab => words.join("-"),
        CaseRule::Snake => words.join("_"),
        CaseRule::ScreamingSnake => words.join("_").to_ascii_uppercase(),
        CaseRule::ScreamingKebab => words.join("-").to_ascii_uppercase(),
        CaseRule::Lower => words.concat(),
        CaseRule::Upper => words.concat().to_ascii_uppercase(),
        CaseRule::Pascal => words.iter().map(|word| capitalize(word)).collect(),
        CaseRule::Camel => {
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

pub(super) struct EnumOptions {
    rename_all: CaseRule,
    pub(super) match_mode: MatchMode,
    pub(super) trim_mode: TrimMode,
    pub(super) receiver_mode: ReceiverMode,
    display: EmitToggle,
    from_str: EmitToggle,
    serialize: EmitToggle,
    deserialize: EmitToggle,
    pub(super) custom_err: Option<Type>,
    vis: Option<Visibility>,
    pub(super) crate_path: RustPath,
    pub(super) serde_crate: RustPath,
}

impl EnumOptions {
    fn from_config(config: &CrateConfig) -> Self {
        let crate_path = config.parsed_crate_path().unwrap_or_else(|| {
            parse_str(naming::CRATE_PATH).unwrap_or_else(|_| parse_quote!(::bok))
        });
        let serde_crate = config
            .parsed_serde_crate()
            .unwrap_or_else(|| parse_quote!(::serde));
        Self {
            rename_all: config.enum_str.rename_all.unwrap_or_default(),
            match_mode: config.enum_str.match_mode.unwrap_or_default(),
            trim_mode: config.enum_str.trim_mode.unwrap_or_default(),
            receiver_mode: config.enum_str.receiver_mode.unwrap_or_default(),
            display: config.enum_str.display.unwrap_or(EmitToggle::Emit),
            from_str: config.enum_str.from_str.unwrap_or(EmitToggle::Emit),
            serialize: config.enum_str.serialize.unwrap_or(EmitToggle::Skip),
            deserialize: config.enum_str.deserialize.unwrap_or(EmitToggle::Skip),
            custom_err: None,
            vis: None,
            crate_path,
            serde_crate,
        }
    }

    fn parse(attrs: &[Attribute], config: &CrateConfig) -> Result<Self> {
        let mut options = Self::from_config(config);
        let mut rename_all: AttrSlot<CaseRule> = AttrSlot::default();
        let mut match_mode: AttrSlot<MatchMode> = AttrSlot::default();
        let mut trim_mode: AttrSlot<TrimMode> = AttrSlot::default();
        let mut receiver_mode: AttrSlot<ReceiverMode> = AttrSlot::default();
        let mut display: AttrSlot<EmitToggle> = AttrSlot::default();
        let mut from_str: AttrSlot<EmitToggle> = AttrSlot::default();
        let mut serde: AttrSlot<EmitToggle> = AttrSlot::default();
        let mut serialize: AttrSlot<EmitToggle> = AttrSlot::default();
        let mut deserialize: AttrSlot<EmitToggle> = AttrSlot::default();
        let mut custom_err: AttrSlot<Type> = AttrSlot::default();
        let mut vis: AttrSlot<Visibility> = AttrSlot::default();
        let mut crate_path: AttrSlot<RustPath> = AttrSlot::default();
        let mut serde_crate: AttrSlot<RustPath> = AttrSlot::default();

        for clause in parse_bok_attrs::<EnumAttr>(attrs)? {
            match clause {
                EnumAttr::Common(CommonAtom::Vis(val, span)) => vis.set(val, span, "vis")?,
                EnumAttr::Common(CommonAtom::Crate(path, span)) => {
                    crate_path.set(path, span, "crate")?;
                }
                EnumAttr::RenameAll(raw, span) => {
                    rename_all.set(parse_case_rule(&raw, span)?, span, "rename_all")?;
                }
                EnumAttr::Match(MatchAtom(mode, span)) => {
                    match_mode.set(mode, span, "case_insensitive/case_sensitive")?;
                }
                EnumAttr::Trim(TrimAtom(mode, span)) => {
                    trim_mode.set(mode, span, "trim/no_trim")?;
                }
                EnumAttr::Receiver(ReceiverAtom(mode, span)) => {
                    receiver_mode.set(mode, span, "copy/no_copy")?;
                }
                EnumAttr::Display(DisplayAtom(toggle, span)) => {
                    display.set(toggle, span, "display/no_display")?;
                }
                EnumAttr::FromStr(FromStrAtom(toggle, span)) => {
                    from_str.set(toggle, span, "from_str/no_from_str")?;
                }
                EnumAttr::Serde(SerdeAtom(toggle, span)) => {
                    serde.set(toggle, span, "serde/no_serde")?;
                }
                EnumAttr::Serialize(SerializeAtom(toggle, span)) => {
                    serialize.set(toggle, span, "serialize/no_serialize")?;
                }
                EnumAttr::Deserialize(DeserializeAtom(toggle, span)) => {
                    deserialize.set(toggle, span, "deserialize/no_deserialize")?;
                }
                EnumAttr::ErrorTy(ty, span) => custom_err.set(*ty, span, "err")?,
                EnumAttr::SerdeCrate(path, span) => {
                    serde_crate.set(path, span, "serde_crate")?;
                }
            }
        }

        validate_serde_flags(&serde, &serialize, &deserialize)?;

        options.rename_all = rename_all.unwrap_or(options.rename_all);
        options.match_mode = match_mode.unwrap_or(options.match_mode);
        options.trim_mode = trim_mode.unwrap_or(options.trim_mode);
        options.receiver_mode = receiver_mode.unwrap_or(options.receiver_mode);
        options.display = display.unwrap_or(options.display);
        options.from_str = from_str.unwrap_or(options.from_str);
        if let Some(toggle) = serde.copied() {
            options.serialize = toggle;
            options.deserialize = toggle;
        }
        options.serialize = serialize.unwrap_or(options.serialize);
        options.deserialize = deserialize.unwrap_or(options.deserialize);
        if let Some(ty) = custom_err.get() {
            options.custom_err = Some(ty.clone());
        }
        if let Some(val) = vis.get() {
            options.vis = Some(val.clone());
        }
        if let Some(path) = crate_path.get() {
            options.crate_path = path.clone();
        }
        if let Some(path) = serde_crate.get() {
            options.serde_crate = path.clone();
        }
        Ok(options)
    }
}

fn validate_serde_flags(
    serde: &AttrSlot<EmitToggle>,
    serialize: &AttrSlot<EmitToggle>,
    deserialize: &AttrSlot<EmitToggle>,
) -> Result<()> {
    let Some((serde_mode, _)) = serde.pair() else {
        return Ok(());
    };
    let serde_kw = match serde_mode {
        EmitToggle::Emit => "serde",
        EmitToggle::Skip => "no_serde",
    };
    if let Some((ser_mode, span)) = serialize.pair() {
        let other_kw = match ser_mode {
            EmitToggle::Emit => "serialize",
            EmitToggle::Skip => "no_serialize",
        };
        let help = match (serde_mode, ser_mode) {
            (EmitToggle::Emit, EmitToggle::Skip) => {
                "use `#[bok(deserialize)]` instead of combining `serde` with `no_serialize`"
            }
            (EmitToggle::Emit, EmitToggle::Emit) => {
                "`serde` already enables both `serialize` and `deserialize`"
            }
            (EmitToggle::Skip, EmitToggle::Emit) => {
                "use `#[bok(serialize, no_deserialize)]` instead of combining `no_serde` with `serialize`"
            }
            (EmitToggle::Skip, EmitToggle::Skip) => {
                "`no_serde` already disables both `serialize` and `deserialize`"
            }
        };
        return Err(MacroError::InvalidUsage {
            message: format!("`{serde_kw}` cannot be combined with `{other_kw}`"),
            help: Some(help),
            span,
        }
        .into());
    }
    if let Some((de_mode, span)) = deserialize.pair() {
        let other_kw = match de_mode {
            EmitToggle::Emit => "deserialize",
            EmitToggle::Skip => "no_deserialize",
        };
        let help = match (serde_mode, de_mode) {
            (EmitToggle::Emit, EmitToggle::Skip) => {
                "use `#[bok(serialize)]` instead of combining `serde` with `no_deserialize`"
            }
            (EmitToggle::Emit, EmitToggle::Emit) => {
                "`serde` already enables both `serialize` and `deserialize`"
            }
            (EmitToggle::Skip, EmitToggle::Emit) => {
                "use `#[bok(no_serialize, deserialize)]` instead of combining `no_serde` with `deserialize`"
            }
            (EmitToggle::Skip, EmitToggle::Skip) => {
                "`no_serde` already disables both `serialize` and `deserialize`"
            }
        };
        return Err(MacroError::InvalidUsage {
            message: format!("`{serde_kw}` cannot be combined with `{other_kw}`"),
            help: Some(help),
            span,
        }
        .into());
    }
    Ok(())
}

#[derive(Default)]
struct VariantOptions {
    rename: AttrSlot<String>,
    aliases: Vec<(String, Span)>,
}

impl VariantOptions {
    fn parse(attrs: &[Attribute]) -> Result<Self> {
        let mut options = Self::default();
        for clause in parse_bok_attrs::<VariantAttr>(attrs)? {
            match clause {
                VariantAttr::Rename(text, span) => options.rename.set(text, span, "rename")?,
                VariantAttr::Alias(text, span) => options.aliases.push((text, span)),
                VariantAttr::Aliases(list) => options.aliases.extend(list),
            }
        }
        Ok(options)
    }
}

pub(super) struct ParsedVariant<'a> {
    pub(super) ident: &'a Ident,
    pub(super) canonical: String,
    pub(super) aliases: Vec<String>,
}

/// Expands `#[derive(EnumStr)]` for a unit-only enum.
pub(crate) fn expand(input: TokenStream) -> Result<TokenStream> {
    crate::expand_derive_with_config(input, expand_with_config)
}

/// Expands `#[derive(EnumStr)]` with an explicit [`CrateConfig`].
pub(crate) fn expand_with_config(
    parsed: &DeriveInput,
    config: &CrateConfig,
) -> Result<TokenStream> {
    let options = EnumOptions::parse(&parsed.attrs, config)?;
    if !parsed.generics.params.is_empty() {
        return Err(MacroError::InvalidUsage {
            message: String::from("`#[derive(EnumStr)]` does not support generic enums"),
            help: None,
            span: parsed.generics.span(),
        }
        .into());
    }

    let variants = unit_variants(parsed, &options)?;
    let vis = options.vis.as_ref().unwrap_or(&parsed.vis);
    let name = &parsed.ident;
    let deprecated = deprecated_attrs(&parsed.attrs);
    let expect_dep = expect_deprecated_attr(&deprecated);
    let dep_track = config.dep_track();

    let inherent = emit_inherent(name, vis, &options, &variants, &deprecated);
    let as_ref_body = if variants.is_empty() {
        quote! { match *self {} }
    } else {
        match options.receiver_mode {
            ReceiverMode::Ref => quote! { Self::as_str(self) },
            ReceiverMode::Copy => quote! { Self::as_str(*self) },
        }
    };
    let as_ref = quote! {
        #expect_dep
        impl ::core::convert::AsRef<str> for #name {
            fn as_ref(&self) -> &str {
                #as_ref_body
            }
        }
    };
    let display = match options.display {
        EmitToggle::Emit => {
            let display_body = if variants.is_empty() {
                quote! {
                    let _ = f;
                    match *self {}
                }
            } else {
                quote! { ::core::fmt::Formatter::write_str(f, #as_ref_body) }
            };
            quote! {
                #expect_dep
                impl ::core::fmt::Display for #name {
                    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                        #display_body
                    }
                }
            }
        }
        EmitToggle::Skip => TokenStream::new(),
    };
    let from_str = match options.from_str {
        EmitToggle::Emit => emit_from_str(name, &options, &variants, &deprecated),
        EmitToggle::Skip => TokenStream::new(),
    };
    let serialize = match options.serialize {
        EmitToggle::Emit => emit_serialize(name, &options, &as_ref_body, &variants, &deprecated),
        EmitToggle::Skip => TokenStream::new(),
    };
    let deserialize = match options.deserialize {
        EmitToggle::Emit => emit_deserialize(name, &options, &variants, &deprecated),
        EmitToggle::Skip => TokenStream::new(),
    };

    Ok(quote! {
        #dep_track
        #inherent
        #as_ref
        #display
        #from_str
        #serialize
        #deserialize
    })
}

fn unit_variants<'a>(
    input: &'a DeriveInput,
    options: &EnumOptions,
) -> Result<Vec<ParsedVariant<'a>>> {
    let Data::Enum(data) = &input.data else {
        return Err(MacroError::InvalidUsage {
            message: String::from("`#[derive(EnumStr)]` only supports enums with unit variants"),
            help: None,
            span: input.ident.span(),
        }
        .into());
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
            return Err(MacroError::InvalidUsage {
                message: String::from(
                    "`#[derive(EnumStr)]` only supports unit variants without fields",
                ),
                help: None,
                span: variant.fields.span(),
            }
            .into());
        }
    }

    let variant_opts = VariantOptions::parse(&variant.attrs)?;
    let (canonical, canonical_span) = variant_opts.rename.pair().map_or_else(
        || {
            (
                format_variant_name(options.rename_all, &variant.ident),
                variant.ident.span(),
            )
        },
        |(text, span)| (text.clone(), span),
    );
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
        return Err(MacroError::InvalidUsage {
            message: format!("duplicate enum string `{token}` (conflicts with `{previous}`)"),
            help: None,
            span,
        }
        .into());
    }
    seen.insert(key, token.to_owned());
    Ok(())
}
