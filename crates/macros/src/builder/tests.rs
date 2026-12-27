use indoc::indoc;
use insta::assert_snapshot;
use proc_macro2::TokenStream;
use quote::ToTokens;
use rstest::rstest;
use syn::{File, Visibility, parse_str, parse2};

use super::expand_derive;
use super::state_mod::child_vis;

fn render_expansion(source: &str) -> String {
    let tokens: TokenStream = source.parse().expect("valid test Rust input");
    let expanded = expand_derive(tokens).expect("macro expansion succeeds");
    let file: File = parse2(expanded).expect("expanded tokens parse as a Rust file");
    prettyplease::unparse(&file)
}

fn expand_error(source: &str) -> String {
    let tokens: TokenStream = source.parse().expect("valid test Rust input");
    expand_derive(tokens)
        .expect_err("macro expansion must reject invalid input")
        .to_string()
}

#[test]
fn expands_basic_builder_with_smart_defaults_and_to_builder() {
    let output = render_expansion(indoc! {r"
        #[derive(Builder)]
        pub struct ClientConfig {
            /// Target hostname.
            pub host: String,
            pub port: u16,
            pub allow_private_hosts: bool,
            pub user_agent: Option<String>,
            #[bok(default = 3_u8)]
            pub retries: u8,
            #[bok(nested)]
            pub tls: TlsConfig,
            #[bok(iter_into)]
            pub headers: BTreeMap<String, String>,
            #[bok(skip)]
            pub internal_id: usize,
        }
    "});
    assert_snapshot!("builder_basic_and_to_builder", output);
}

#[test]
fn expands_generics_lifetimes_const_params_and_overrides() {
    let output = render_expansion(indoc! {r"
        #[derive(Builder)]
        #[bok(overwritable, exact, bool_param)]
        pub(crate) struct Frame<'a, T: Clone, const N: usize>
        where
            T: Send,
        {
            pub label: &'a str,
            #[bok(into)]
            pub tag: String,
            pub active: bool,
            #[bok(with = |a: u16, b: u16| (a, b))]
            pub range: (u16, u16),
            #[bok(iter)]
            pub items: Vec<T>,
            #[bok(nested)]
            pub extra: Option<Extra>,
            #[bok(default)]
            pub fixed: [u8; N],
        }
    "});
    assert_snapshot!("builder_generics_lifetimes_const_and_overrides", output);
}

#[test]
fn expands_custom_names_no_to_builder_and_scoped_options() {
    let output = render_expansion(indoc! {r#"
        #[derive(Builder)]
        #[bok(
            builder(
                builder_name = "CustomMaker",
                state_mod = "custom_state",
                start_fn = "start",
                finish_fn = "finish",
                no_to_builder,
                crate = my_bok,
                vis = pub(crate)
            ),
            with(prefix = "set_"),
            getters(mut)
        )]
        struct Service {
            #[bok(builder(rename = "kind"))]
            r#type: String,
            #[bok(overwritable, vis = pub)]
            port: u16,
        }
    "#});
    assert_snapshot!("builder_custom_names_no_to_builder_and_scoped", output);
}

#[test]
fn expands_start_fn_getters_derives_on_rules_const_and_default_impl() {
    let output = render_expansion(indoc! {r#"
        #[derive(Builder)]
        #[bok(derive(Clone, Debug, PartialEq, Eq), on(String, into), getter)]
        pub struct Request {
            #[bok(start_fn)]
            pub method: String,
            #[bok(required)]
            pub trace_id: Option<String>,
            #[bok(push_into = "add_tag")]
            pub tags: Vec<String>,
            #[bok(no_bool_setter)]
            pub dry_run: bool,
        }
    "#});
    assert_snapshot!("builder_parity_features", output);
}

#[rstest]
#[case::public("pub", 1, "pub")]
#[case::public_nested("pub", 2, "pub")]
#[case::inherited("", 1, "pub (super)")]
#[case::inherited_nested("", 2, "pub (in super :: super)")]
#[case::pub_crate("pub(crate)", 1, "pub (crate)")]
#[case::pub_self("pub(self)", 1, "pub (in super)")]
#[case::pub_super("pub(super)", 1, "pub (in super :: super)")]
#[case::pub_in_super("pub(in super::foo)", 2, "pub (in super :: super :: super :: foo)")]
#[case::pub_in_crate("pub(in crate::foo)", 2, "pub (in crate :: foo)")]
fn computes_exact_child_visibility(
    #[case] input: &str,
    #[case] depth: usize,
    #[case] expected: &str,
) {
    let vis: Visibility = parse_str(input).expect("valid visibility");
    let computed = child_vis(&vis, depth).into_token_stream().to_string();
    assert_eq!(computed, expected);
}

#[rstest]
#[case::enum_rejected(
    "pub enum Mode { Fast }",
    "`#[derive(Builder)]` only supports structs with named fields, not enums"
)]
#[case::tuple_struct_rejected(
    "pub struct Wrapper(pub u32);",
    "`#[derive(Builder)]` requires a struct with named fields; tuple structs are not supported"
)]
#[case::unit_struct_rejected(
    "pub struct Marker;",
    "`#[derive(Builder)]` requires a struct with named fields; unit structs have no fields"
)]
#[case::union_rejected(
    "pub union Raw { a: u32 }",
    "`#[derive(Builder)]` only supports structs with named fields, not unions"
)]
#[case::conflicting_to_builder_opts(
    r#"#[bok(to_builder_fn = "a", no_to_builder)] pub struct Bad { pub x: u8 }"#,
    "duplicate or conflicting `#[bok(to_builder_fn/no_to_builder)]` option"
)]
#[case::invalid_builder_name(
    r#"#[bok(builder_name = "123")] pub struct Bad { pub x: u8 }"#,
    "`builder_name` must be a valid Rust identifier: expected identifier"
)]
#[case::flag_on_non_bool(
    "pub struct Bad { #[bok(flag)] pub count: u32 }",
    "`#[bok(flag)]` and `#[bok(bool_param)]` are only valid on `bool` fields"
)]
#[case::iter_on_non_collection(
    "pub struct Bad { #[bok(iter)] pub count: u32 }",
    "`#[bok(iter)]` / `#[bok(iter_into)]` requires a known collection type (`Vec`, `BTreeSet`, `HashSet`, `BTreeMap`, `HashMap`, etc.)"
)]
#[case::untyped_custom_with(
    "pub struct Bad { #[bok(with = |x| x)] pub count: u32 }",
    "`#[bok(with = |...| ...)]` requires explicit parameter types (e.g. `|a: T, b: U| ...`)"
)]
#[case::reserved_bare_self_rename(
    r#"pub struct Bad { #[bok(rename = "self")] pub count: u32 }"#,
    r#"cannot generate method `self` without a prefix; add a prefix or `#[bok(rename = "...")]`"#
)]
#[case::slot_collision(
    "pub struct Bad { pub foo_bar: u8, pub fooBar: u8 }",
    "builder state slot `FooBar` collides with another field"
)]
#[case::typo_struct_option(
    "#[bok(overwritabel)] pub struct Bad { pub count: u32 }",
    "unknown `#[bok(overwritabel)]` option on struct; did you mean `overwritable`?"
)]
#[case::typo_field_option(
    "pub struct Bad { #[bok(defaltx)] pub count: u32 }",
    "unknown `#[bok(defaltx)]` option on field; did you mean `default`?"
)]
#[case::reserved_bok_state_field(
    "pub struct Bad { pub __bok_state: u8 }",
    "field name `__bok_state` is reserved by `bok` builders"
)]
#[case::reserved_direct_field(
    "pub struct Bad { #[bok(field)] pub __bok_state: u8 }",
    "field name `__bok_state` is reserved by `bok` builders"
)]
#[case::direct_field_with_default(
    "pub struct Bad { #[bok(field, default)] pub items: Vec<u8> }",
    "`#[bok(field)]` cannot be combined with `default`"
)]
#[case::direct_field_with_skip(
    "pub struct Bad { #[bok(field, skip)] pub items: Vec<u8> }",
    "`#[bok(field)]` cannot be combined with `skip`"
)]
#[case::direct_field_with_into(
    "pub struct Bad { #[bok(field, into)] pub items: Vec<u8> }",
    "`#[bok(field)]` cannot be combined with `into`/`exact`"
)]
fn rejects_invalid_inputs_with_clear_diagnostics(#[case] source: &str, #[case] expected: &str) {
    assert_eq!(expand_error(source), expected);
}

#[rstest]
#[case::acronym_pair(&["a_b", "ab"], &["__bok_field_a_b", "__bok_field_ab"])]
#[case::leading_underscore_and_collision(
    &["_state", "state"],
    &["__bok_field_state", "__bok_field_state_2"]
)]
#[case::underscores_only(&["__", "field"], &["__bok_field_field", "__bok_field_field_2"])]
fn generates_unique_snake_case_storage_idents(#[case] inputs: &[&str], #[case] expected: &[&str]) {
    use std::collections::BTreeSet;

    use proc_macro2::Span;

    use super::spec::unique_storage_ident;

    let mut seen = BTreeSet::new();
    let actual: Vec<String> = inputs
        .iter()
        .map(|name| unique_storage_ident(name, &mut seen, Span::call_site()).to_string())
        .collect();
    assert_eq!(actual, expected);
}
