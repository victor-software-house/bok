//! Code emission for `#[derive(bok::EnumStr)]`.

use std::iter;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{Attribute, Ident, LitByteStr, Visibility};

use super::{EnumOptions, ParsedVariant};
use crate::attr::{MatchMode, ReceiverMode, TrimMode, expect_deprecated_attr};

pub(super) fn emit_inherent(
    name: &Ident,
    vis: &Visibility,
    options: &EnumOptions,
    variants: &[ParsedVariant<'_>],
    deprecated: &[Attribute],
) -> TokenStream {
    let variant_idents: Vec<&Ident> = variants.iter().map(|variant| variant.ident).collect();
    let canonical_names: Vec<&str> = variants
        .iter()
        .map(|variant| variant.canonical.as_str())
        .collect();
    let all_names: Vec<&str> = variants
        .iter()
        .flat_map(|variant| {
            iter::once(variant.canonical.as_str()).chain(variant.aliases.iter().map(String::as_str))
        })
        .collect();
    let as_str_arms = variants.iter().map(|variant| {
        let ident = variant.ident;
        let canonical = variant.canonical.as_str();
        quote! { Self::#ident => #canonical }
    });
    let as_str_fn = match options.receiver_mode {
        ReceiverMode::Ref => quote! {
            /// Returns the canonical string name of this variant.
            #(#deprecated)*
            #[must_use]
            #vis const fn as_str(&self) -> &'static str {
                match *self {
                    #(#as_str_arms,)*
                }
            }
        },
        ReceiverMode::Copy => quote! {
            /// Returns the canonical string name of this variant.
            #(#deprecated)*
            #[must_use]
            #vis const fn as_str(self) -> &'static str {
                match self {
                    #(#as_str_arms,)*
                }
            }
        },
    };
    let parse_str_fn = emit_const_parse_str(vis, options, variants, deprecated);
    let variants_doc = format!(" All variants of `{name}` in declaration order.");
    let names_doc = format!(" Canonical string names of every `{name}` variant.");
    let all_names_doc = format!(" Canonical names and aliases of every `{name}` variant.");
    let expect_dep = expect_deprecated_attr(deprecated);

    quote! {
        #expect_dep
        impl #name {
            #[doc = #variants_doc]
            #(#deprecated)*
            #vis const VARIANTS: &'static [Self] = &[#(Self::#variant_idents),*];

            #[doc = #names_doc]
            #(#deprecated)*
            #vis const NAMES: &'static [&'static str] = &[#(#canonical_names),*];

            #[doc = #all_names_doc]
            #(#deprecated)*
            #vis const ALL_NAMES: &'static [&'static str] = &[#(#all_names),*];

            #as_str_fn

            #parse_str_fn
        }
    }
}

fn emit_const_parse_str(
    vis: &Visibility,
    options: &EnumOptions,
    variants: &[ParsedVariant<'_>],
    deprecated: &[Attribute],
) -> TokenStream {
    let crate_path = &options.crate_path;
    let trim_stmt = match options.trim_mode {
        TrimMode::Exact => TokenStream::new(),
        TrimMode::Trim => quote! { let input = ::core::primitive::str::trim_ascii(input); },
    };
    let body = if variants.is_empty() {
        quote! {
            let _ = input;
            ::core::option::Option::None
        }
    } else {
        match options.match_mode {
            MatchMode::Sensitive => {
                let arms = variants.iter().map(|variant| {
                    let ident = variant.ident;
                    let tokens = iter::once(variant.canonical.as_str())
                        .chain(variant.aliases.iter().map(String::as_str))
                        .map(|tok| LitByteStr::new(tok.as_bytes(), Span::call_site()));
                    quote! { #(#tokens)|* => ::core::option::Option::Some(Self::#ident) }
                });
                quote! {
                    match ::core::primitive::str::as_bytes(input) {
                        #(#arms,)*
                        _ => ::core::option::Option::None,
                    }
                }
            }
            MatchMode::Insensitive => {
                let checks = variants.iter().map(|variant| {
                    let ident = variant.ident;
                    let conds = iter::once(variant.canonical.as_str())
                        .chain(variant.aliases.iter().map(String::as_str))
                        .map(|token| {
                            quote! { #crate_path::__private::eq_ignore_ascii_case(input, #token) }
                        });
                    quote! {
                        if #(#conds)||* {
                            return ::core::option::Option::Some(Self::#ident);
                        }
                    }
                });
                quote! {
                    #(#checks)*
                    ::core::option::Option::None
                }
            }
        }
    };

    quote! {
        /// Parses a string into a variant at compile time or run time.
        #(#deprecated)*
        #[must_use]
        #vis const fn parse_str(input: &str) -> ::core::option::Option<Self> {
            #trim_stmt
            #body
        }
    }
}

pub(super) fn emit_from_str(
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
    let trim_stmt = match options.trim_mode {
        TrimMode::Exact => TokenStream::new(),
        TrimMode::Trim => quote! { let input = ::core::primitive::str::trim_ascii(input); },
    };
    let raw_err = quote! {
        #crate_path::ParseEnumError::for_input(
            ::core::stringify!(#name),
            input,
            Self::NAMES,
            #sensitivity,
        )
    };
    let (err_ty, err_expr) = match &options.custom_err {
        Some(custom) => (
            quote! { #custom },
            quote! { ::core::convert::From::from(#raw_err) },
        ),
        None => (quote! { #crate_path::ParseEnumError }, raw_err),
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

    let expect_dep = expect_deprecated_attr(deprecated);
    quote! {
        #expect_dep
        impl ::core::str::FromStr for #name {
            type Err = #err_ty;

            fn from_str(input: &str) -> ::core::result::Result<Self, Self::Err> {
                #trim_stmt
                #body
            }
        }
    }
}

pub(super) fn emit_serialize(
    name: &Ident,
    options: &EnumOptions,
    as_ref_body: &TokenStream,
    variants: &[ParsedVariant<'_>],
    deprecated: &[Attribute],
) -> TokenStream {
    let serde_crate = &options.serde_crate;
    let expect_dep = expect_deprecated_attr(deprecated);
    let body = if variants.is_empty() {
        quote! {
            let _ = serializer;
            match *self {}
        }
    } else {
        quote! { #serde_crate::Serializer::serialize_str(serializer, #as_ref_body) }
    };
    quote! {
        #expect_dep
        impl #serde_crate::Serialize for #name {
            fn serialize<__BokS>(
                &self,
                serializer: __BokS,
            ) -> ::core::result::Result<__BokS::Ok, __BokS::Error>
            where
                __BokS: #serde_crate::Serializer,
            {
                #body
            }
        }
    }
}

pub(super) fn emit_deserialize(
    name: &Ident,
    options: &EnumOptions,
    variants: &[ParsedVariant<'_>],
    deprecated: &[Attribute],
) -> TokenStream {
    let serde_crate = &options.serde_crate;
    let expect_dep = expect_deprecated_attr(deprecated);
    let expecting_msg = format_expecting_variants(variants);

    quote! {
        #expect_dep
        impl<'__bok_de> #serde_crate::Deserialize<'__bok_de> for #name {
            fn deserialize<__BokD>(
                deserializer: __BokD,
            ) -> ::core::result::Result<Self, __BokD::Error>
            where
                __BokD: #serde_crate::Deserializer<'__bok_de>,
            {
                struct __BokVisitor;

                impl #serde_crate::de::Visitor<'_> for __BokVisitor {
                    type Value = #name;

                    fn expecting(
                        &self,
                        formatter: &mut ::core::fmt::Formatter<'_>,
                    ) -> ::core::fmt::Result {
                        ::core::fmt::Formatter::write_str(formatter, #expecting_msg)
                    }

                    fn visit_str<__BokE>(
                        self,
                        v: &str,
                    ) -> ::core::result::Result<Self::Value, __BokE>
                    where
                        __BokE: #serde_crate::de::Error,
                    {
                        match <Self::Value>::parse_str(v) {
                            ::core::option::Option::Some(value) => ::core::result::Result::Ok(value),
                            ::core::option::Option::None => ::core::result::Result::Err(
                                <__BokE as #serde_crate::de::Error>::unknown_variant(
                                    v,
                                    <Self::Value>::NAMES,
                                ),
                            ),
                        }
                    }
                }

                #serde_crate::Deserializer::deserialize_str(deserializer, __BokVisitor)
            }
        }
    }
}

fn format_expecting_variants(variants: &[ParsedVariant<'_>]) -> String {
    match variants {
        [] => String::from("no valid variant"),
        [only] => format!("variant `{}`", only.canonical),
        many => {
            let names: Vec<String> = many.iter().map(|v| format!("`{}`", v.canonical)).collect();
            format!("one of {}", names.join(", "))
        }
    }
}
