//! Emits `crates/macros/src/syntax/defaults/generated.rs` from
//! [`DefaultsSchema`] via `quote!`.

use proc_macro2::TokenStream;
use quote::quote;

use super::tokens::{parse_ident, str_or_pattern, unsuffixed_u64};
use crate::{
    error::CodegenError,
    schema::defaults::{
        CaseStyleEntry, ContainersSchema, DefaultsSchema, DurationEntry, FormatsSchema,
        IdentifiersSchema, LeavesSchema, NamingSchema,
    },
};

/// Emits `crates/macros/src/syntax/defaults/generated.rs` as a [`TokenStream`].
pub(crate) fn render_defaults(schema: &DefaultsSchema) -> Result<TokenStream, CodegenError> {
    let DefaultsSchema {
        leaves,
        containers,
        identifiers,
        naming,
        case_styles,
        formats,
        durations,
    } = schema;

    let case_rule_block = emit_case_rule(case_styles)?;
    let naming_mod = emit_naming_mod(naming);
    let duration_specs = emit_duration_specs(durations);
    let leaf_fn = emit_leaf_class(leaves);
    let container_fns = emit_container_fns(containers);
    let ident_fns = emit_identifier_fns(identifiers);
    let format_fn = emit_format_canonical(formats);

    Ok(quote! {
        #![doc = " Generated compile-time defaults, type classifications, naming constants,"]
        #![doc = " enum case styles, format aliases, and duration unit tables."]

        /// Syntactic category of a non-generic leaf type name.
        #[cfg(any(
            feature = "with",
            feature = "getter",
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml",
            feature = "partial"
        ))]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum LeafClass {
            /// Rust `bool` primitive.
            Bool,
            /// Built-in `Copy` primitive or std value type.
            CopyPrim,
            /// Owned `String`.
            OwnedString,
            /// Owned `PathBuf`.
            OwnedPath,
        }

        /// Syntactic category of a generic collection container.
        #[cfg(any(feature = "with", feature = "builder"))]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum ContainerArity {
            /// Single-element sequence or set container.
            Sequence,
            /// Key-value map container.
            Map,
        }

        /// Method that adds one item to a collection.
        #[cfg(any(feature = "with", feature = "builder"))]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum AppendMethod {
            /// `push(value)` (`Vec`, `BinaryHeap`).
            Push,
            /// `push_back(value)` (`VecDeque`, `LinkedList`).
            PushBack,
            /// `insert(value)` (`BTreeSet`, `HashSet`, `IndexSet`).
            InsertSet,
            /// `insert(key, value)` (`BTreeMap`, `HashMap`, `IndexMap`).
            InsertMap,
        }

        /// Declarative duration unit entry generated from `codegen/schema/defaults.toml`.
        #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) struct DurationSpec {
            pub(crate) suffix: &'static str,
            pub(crate) ctor: &'static str,
            pub(crate) scale: u64,
        }

        #case_rule_block
        #naming_mod
        #duration_specs
        #leaf_fn
        #container_fns
        #ident_fns
        #format_fn
    })
}

fn emit_case_rule(styles: &[CaseStyleEntry]) -> Result<TokenStream, CodegenError> {
    let variants: Vec<TokenStream> = styles
        .iter()
        .enumerate()
        .map(|(idx, CaseStyleEntry { variant, name: _ })| {
            let ident = parse_ident(variant, "defaults.case_styles.variant")?;
            let default_attr = (idx == 0).then(|| quote! { #[default] });
            Ok(quote! { #default_attr #ident })
        })
        .collect::<Result<_, CodegenError>>()?;

    let names: Vec<&str> = styles.iter().map(|entry| entry.name.as_str()).collect();
    let match_arms: Vec<TokenStream> = styles
        .iter()
        .map(|CaseStyleEntry { variant, name }| {
            let ident = parse_ident(variant, "defaults.case_styles.variant")?;
            Ok(quote! { #name => Some(Self::#ident), })
        })
        .collect::<Result<_, CodegenError>>()?;

    Ok(quote! {
        /// Naming convention for `#[derive(bok::EnumStr)]` `rename_all`.
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
        pub(crate) enum CaseRule {
            #(#variants,)*
        }

        impl CaseRule {
            /// Every supported `rename_all` case style name.
            pub(crate) const ALL_NAMES: &'static [&'static str] = &[#(#names,)*];

            /// Parses one `rename_all` style string into a [`CaseRule`].
            pub(crate) fn from_name(raw: &str) -> Option<Self> {
                match raw {
                    #(#match_arms)*
                    _ => None,
                }
            }
        }
    })
}

fn emit_naming_mod(naming: &NamingSchema) -> TokenStream {
    let NamingSchema {
        crate_path,
        with_prefix,
        clear_prefix,
        maybe_prefix,
        builder_getter_prefix,
        getter_prefix,
        mut_suffix,
        builder_prefix,
        builder_suffix,
        state_mod_suffix,
        state_param,
        field_storage_prefix,
        call_fn_prefix,
        start_fn,
        finish_fn,
        fn_finish_fn,
        to_builder_fn,
        defaults_const,
        defaults_fn,
        partial_prefix,
    } = naming;

    quote! {
        /// Built-in naming conventions generated from `[naming]` in `defaults.toml`.
        pub(crate) mod naming {
            #[cfg(any(
                feature = "builder",
                feature = "enum-str",
                feature = "defaults-toml",
                feature = "defaults-yaml"
            ))]
            pub(crate) const CRATE_PATH: &str = #crate_path;
            #[cfg(feature = "with")]
            pub(crate) const WITH_PREFIX: &str = #with_prefix;
            #[cfg(any(feature = "with", feature = "builder"))]
            pub(crate) const CLEAR_PREFIX: &str = #clear_prefix;
            #[cfg(any(feature = "with", feature = "builder"))]
            pub(crate) const MAYBE_PREFIX: &str = #maybe_prefix;
            #[cfg(feature = "builder")]
            pub(crate) const BUILDER_GETTER_PREFIX: &str = #builder_getter_prefix;
            #[cfg(feature = "getter")]
            pub(crate) const GETTER_PREFIX: &str = #getter_prefix;
            #[cfg(feature = "getter")]
            pub(crate) const MUT_SUFFIX: &str = #mut_suffix;
            #[cfg(feature = "builder")]
            pub(crate) const BUILDER_PREFIX: &str = #builder_prefix;
            #[cfg(feature = "builder")]
            pub(crate) const BUILDER_SUFFIX: &str = #builder_suffix;
            #[cfg(feature = "builder")]
            pub(crate) const STATE_MOD_SUFFIX: &str = #state_mod_suffix;
            #[cfg(feature = "builder")]
            pub(crate) const STATE_PARAM: &str = #state_param;
            #[cfg(feature = "builder")]
            pub(crate) const FIELD_STORAGE_PREFIX: &str = #field_storage_prefix;
            #[cfg(feature = "builder")]
            pub(crate) const CALL_FN_PREFIX: &str = #call_fn_prefix;
            #[cfg(feature = "builder")]
            pub(crate) const START_FN: &str = #start_fn;
            #[cfg(feature = "builder")]
            pub(crate) const FINISH_FN: &str = #finish_fn;
            #[cfg(feature = "builder")]
            pub(crate) const FN_FINISH_FN: &str = #fn_finish_fn;
            #[cfg(feature = "builder")]
            pub(crate) const TO_BUILDER_FN: &str = #to_builder_fn;
            #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
            pub(crate) const DEFAULTS_CONST: &str = #defaults_const;
            #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
            pub(crate) const DEFAULTS_FN: &str = #defaults_fn;
            #[cfg(feature = "partial")]
            pub(crate) const PARTIAL_PREFIX: &str = #partial_prefix;
        }
    }
}

fn emit_duration_specs(durations: &[DurationEntry]) -> TokenStream {
    let entries = durations.iter().map(
        |DurationEntry {
             suffix,
             ctor,
             scale,
         }| {
            let scale_lit = unsuffixed_u64(*scale);
            quote! {
                DurationSpec {
                    suffix: #suffix,
                    ctor: #ctor,
                    scale: #scale_lit,
                }
            }
        },
    );

    quote! {
        /// Built-in duration unit table.
        #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
        pub(crate) const DURATION_SPECS: &[DurationSpec] = &[#(#entries,)*];
    }
}

fn emit_leaf_class(leaves: &LeavesSchema) -> TokenStream {
    let LeavesSchema {
        bool: bool_tys,
        copy,
        owned_string,
        owned_path,
    } = leaves;
    let bool_pat = str_or_pattern(bool_tys);
    let copy_pat = str_or_pattern(copy);
    let string_pat = str_or_pattern(owned_string);
    let path_pat = str_or_pattern(owned_path);

    quote! {
        /// Classifies a non-generic leaf type identifier.
        #[cfg(any(
            feature = "with",
            feature = "getter",
            feature = "builder",
            feature = "defaults-toml",
            feature = "defaults-yaml",
            feature = "partial"
        ))]
        pub(crate) fn leaf_class(name: &str) -> Option<LeafClass> {
            match name {
                #bool_pat => Some(LeafClass::Bool),
                #copy_pat => Some(LeafClass::CopyPrim),
                #string_pat => Some(LeafClass::OwnedString),
                #path_pat => Some(LeafClass::OwnedPath),
                _ => None,
            }
        }
    }
}

fn emit_container_fns(containers: &ContainersSchema) -> TokenStream {
    let ContainersSchema {
        sequence,
        push_seq,
        push_back_seq,
        insert_seq,
        map,
    } = containers;
    let seq_pat = str_or_pattern(sequence);
    let map_pat = str_or_pattern(map);
    let push_pat = str_or_pattern(push_seq);
    let push_back_pat = str_or_pattern(push_back_seq);
    let insert_pat = str_or_pattern(insert_seq);

    quote! {
        /// Returns the container arity for a recognized generic collection.
        #[cfg(any(feature = "with", feature = "builder"))]
        pub(crate) fn container_arity(name: &str) -> Option<ContainerArity> {
            match name {
                #seq_pat => Some(ContainerArity::Sequence),
                #map_pat => Some(ContainerArity::Map),
                _ => None,
            }
        }

        /// Returns the single-element append method for a recognized collection.
        #[cfg(any(feature = "with", feature = "builder"))]
        pub(crate) fn append_method(name: &str) -> Option<AppendMethod> {
            match name {
                #push_pat => Some(AppendMethod::Push),
                #push_back_pat => Some(AppendMethod::PushBack),
                #insert_pat => Some(AppendMethod::InsertSet),
                #map_pat => Some(AppendMethod::InsertMap),
                _ => None,
            }
        }
    }
}

fn emit_identifier_fns(identifiers: &IdentifiersSchema) -> TokenStream {
    let IdentifiersSchema {
        reserved_bare,
        reserved_builder_fields,
    } = identifiers;
    let bare_pat = str_or_pattern(reserved_bare);
    let builder_pat = str_or_pattern(reserved_builder_fields);

    quote! {
        /// Returns `true` when `name` cannot be used as an unprefixed method identifier.
        #[cfg(any(feature = "with", feature = "getter", feature = "builder"))]
        pub(crate) fn is_reserved_bare(name: &str) -> bool {
            matches!(name, #bare_pat)
        }

        /// Returns `true` when `name` is reserved internally by generated builder structs.
        #[cfg(feature = "builder")]
        pub(crate) fn is_reserved_builder_field(name: &str) -> bool {
            matches!(name, #builder_pat)
        }
    }
}

fn emit_format_canonical(formats: &FormatsSchema) -> TokenStream {
    let FormatsSchema { toml, yaml } = formats;
    let toml_pat = str_or_pattern(toml);
    let yaml_pat = str_or_pattern(yaml);

    quote! {
        /// Resolves a file extension or `format = "..."` alias to its canonical format name.
        #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
        pub(crate) fn format_canonical(token: &str) -> Option<&'static str> {
            match token {
                #toml_pat => Some("toml"),
                #yaml_pat => Some("yaml"),
                _ => None,
            }
        }
    }
}
