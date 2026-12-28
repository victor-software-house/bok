//! Emits module headers and imports for grammar files.

use proc_macro2::TokenStream;
use quote::quote;

use crate::schema::grammar::GrammarModule;

pub(super) fn emit_atoms_preamble() -> TokenStream {
    quote! {
        #![doc = " Generated semantic attribute atoms and single-source keyword parsers for `#[bok(...)]`."]

        use proc_macro2::Span;
        use syn::parse::ParseStream;
        #[cfg(any(
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml"
        ))]
        use syn::Ident;
        use syn::{Path as RustPath, Result, Visibility};

        #[cfg(any(
            feature = "with",
            feature = "getter",
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml",
            feature = "partial"
        ))]
        use crate::attr::complex::{
            parse_field_getter_enabled, parse_map_conv, parse_partial_nested,
        };
        use crate::attr::parse::parse_eq;
        #[cfg(any(
            feature = "with",
            feature = "getter",
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml",
            feature = "partial"
        ))]
        use crate::attr::parse::{
            parse_ident_lit, parse_non_empty_str, parse_prefix_lit, parse_suffix_lit,
        };
        #[cfg(any(
            feature = "with",
            feature = "getter",
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml",
            feature = "partial"
        ))]
        use crate::attr::selection::{
            FieldSelection, parse_except_selection, parse_only_selection,
        };
        #[cfg(any(feature = "with", feature = "builder"))]
        use crate::attr::policies::{BoolPolicy, FieldConv, IntoPolicy};
        #[cfg(feature = "builder")]
        use crate::attr::policies::{BuilderGetterDefault, BuilderGetterToggle, OverwritePolicy};
        #[cfg(any(
            feature = "with",
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml"
        ))]
        use crate::attr::policies::ConstMode;
        #[cfg(any(
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml",
            feature = "partial"
        ))]
        use crate::attr::policies::DefaultImplMode;
        #[cfg(feature = "enum-str")]
        use crate::attr::policies::{EmitToggle, MatchMode, ReceiverMode, TrimMode};
        #[cfg(feature = "getter")]
        use crate::attr::policies::{GetterReturn, MutPolicy};
        #[cfg(feature = "with")]
        use crate::attr::policies::NestedDefault;
        #[cfg(feature = "partial")]
        use crate::attr::policies::{PartialNestedMode, WrapOptionMode};
        #[cfg(any(
            feature = "with",
            feature = "getter",
            feature = "builder",
            feature = "partial"
        ))]
        use crate::attr::policies::PrefixPolicy;
        #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
        use crate::attr::policies::UnknownPolicy;
    }
}

pub(super) fn emit_module_preamble(module: GrammarModule) -> TokenStream {
    match module {
        GrammarModule::StructGrammar => emit_struct_preamble(),
        GrammarModule::FieldGrammar => emit_field_preamble(),
        GrammarModule::EnumGrammar => emit_enum_preamble(),
        GrammarModule::SubGrammars => emit_sub_preamble(),
    }
}

fn emit_struct_preamble() -> TokenStream {
    quote! {
        #![doc = " Composed lexical AST grammars for struct and function-builder `#[bok(...)]` attributes."]

        use proc_macro2::Span;
        #[cfg(feature = "partial")]
        use proc_macro2::TokenStream;
        use syn::{Result, Visibility};
        #[cfg(feature = "partial")]
        use syn::{Ident, Path as RustPath};
        use syn::parse::{Parse, ParseStream};
        use syn::token::Paren;

        #[cfg(not(all(
            feature = "with",
            feature = "getter",
            feature = "builder",
            feature = "partial",
            any(feature = "defaults-toml", feature = "defaults-yaml")
        )))]
        use super::atoms;
        #[cfg(any(feature = "with", feature = "getter", feature = "partial"))]
        use super::atoms::AffixAtom;
        use super::atoms::{CommonAtom, FieldSelectionAtom};
        #[cfg(any(
            feature = "with",
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml"
        ))]
        use super::atoms::ConstAtom;
        #[cfg(any(
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml",
            feature = "partial"
        ))]
        use super::atoms::DefaultImplAtom;
        #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
        use super::atoms::DefaultsClause;
        #[cfg(feature = "with")]
        use super::atoms::NestedAtom;
        #[cfg(feature = "partial")]
        use super::atoms::PartialWrapOptionAtom;
        #[cfg(any(feature = "getter", feature = "partial"))]
        use super::atoms::SuffixAtom;
        #[cfg(any(feature = "with", feature = "builder"))]
        use super::atoms::{BoolAtom, InputConvAtom};
        #[cfg(feature = "builder")]
        use super::atoms::{
            BuilderAffixAtom, BuilderGetterAtom, BuilderNaming, OverwriteAtom, ToBuilderAtom,
        };
        #[cfg(feature = "getter")]
        use super::atoms::{GetterViewAtom, MutAtom};
        #[cfg(feature = "builder")]
        use crate::attr::complex::parse_into_future_atom;
        use crate::attr::complex::{
            parse_derive_atom, parse_on_atom, parse_partial_attrs, parse_partial_derives,
        };
        use crate::attr::parse::{parse_eq, parse_ident_lit, parse_kw, parse_scope_list};
        #[cfg(feature = "builder")]
        use crate::attr::policies::{BuilderDerives, IntoFutureMode};
        use crate::error::MacroError;
        #[cfg(any(feature = "with", feature = "builder"))]
        use crate::type_pattern::OnRule;
    }
}

fn emit_field_preamble() -> TokenStream {
    quote! {
        #![doc = " Composed lexical AST grammars for struct-field and function-parameter `#[bok(...)]` attributes."]

        use proc_macro2::Span;
        #[cfg(feature = "partial")]
        use proc_macro2::TokenStream;
        #[cfg(any(
            feature = "with",
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml"
        ))]
        use syn::ExprClosure;
        use syn::parse::{Parse, ParseStream};
        use syn::token::Paren;
        use syn::{Result, Visibility};

        #[cfg(not(all(
            feature = "with",
            feature = "getter",
            feature = "builder",
            feature = "partial"
        )))]
        use super::atoms;
        #[cfg(any(feature = "with", feature = "getter", feature = "partial"))]
        use super::atoms::AffixAtom;
        #[cfg(any(
            feature = "with",
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml"
        ))]
        use super::atoms::ConstAtom;
        #[cfg(any(feature = "with", feature = "builder"))]
        use super::atoms::{BoolAtom, FieldConvAtom, InputConvAtom};
        #[cfg(feature = "builder")]
        use super::atoms::{FieldGetterAtom, OverwriteAtom, SetterAffixAtom};
        #[cfg(feature = "getter")]
        use super::atoms::{GetterViewAtom, MutAtom};
        #[cfg(any(feature = "getter", feature = "partial"))]
        use super::atoms::SuffixAtom;
        #[cfg(feature = "partial")]
        use super::atoms::{PartialNestedAtom, PartialWrapOptionAtom};
        use crate::attr::complex::{
            parse_each_atom, parse_fallback_atom, parse_inline_atom, parse_map_closure,
            parse_partial_attrs,
        };
        use crate::attr::parse::{
            parse_eq, parse_ident_stem, parse_kw, parse_non_empty_str, parse_optional_scope_list,
        };
        #[cfg(any(
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml"
        ))]
        use crate::attr::policies::DefaultFallback;
        #[cfg(any(feature = "with", feature = "builder"))]
        use crate::attr::policies::EachSpec;
        #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
        use crate::attr::policies::InlineMode;
        use crate::error::MacroError;
    }
}

fn emit_enum_preamble() -> TokenStream {
    quote! {
        #![doc = " Lexical AST grammar for `#[derive(bok::EnumStr)]` enum and variant attributes."]

        use proc_macro2::Span;
        use syn::parse::{Parse, ParseStream};
        use syn::{Path as RustPath, Result, Type};

        use super::atoms::{
            CommonAtom, DeserializeAtom, DisplayAtom, FromStrAtom, MatchAtom, ReceiverAtom,
            SerdeAtom, SerializeAtom, TrimAtom,
        };
        use crate::attr::parse::{
            parse_eq, parse_kw, parse_non_empty_str, parse_non_empty_str_list,
        };
        use crate::error::MacroError;
    }
}

fn emit_sub_preamble() -> TokenStream {
    quote! {
        #![doc = " Parenthesized sub-grammars for `on(...)`, `getter(...)`, `derive(...)`,"]
        #![doc = " `into_future(...)`, `inline(...)`, and `each(...)`."]

        use proc_macro2::Span;
        use syn::parse::{Parse, ParseStream};
        use syn::{Result, Visibility};

        #[cfg(not(feature = "builder"))]
        use super::atoms;
        #[cfg(feature = "builder")]
        use super::atoms::OverwriteAtom;
        #[cfg(any(feature = "with", feature = "builder"))]
        use super::atoms::{BoolAtom, InputConvAtom};
        use crate::attr::parse::{parse_eq, parse_ident_stem, parse_kw, parse_prefix_lit};
        #[cfg(feature = "builder")]
        use crate::attr::policies::{GetterReturn, PrefixPolicy};
        use crate::error::MacroError;
    }
}
