use indoc::indoc;
use insta::assert_snapshot;
use proc_macro2::TokenStream;
use rstest::rstest;
use syn::File;

use super::expand;

fn render_expansion(source: &str) -> String {
    let tokens: TokenStream = source.parse().expect("valid test Rust input");
    let expanded = expand(tokens).expect("macro expansion succeeds");
    let file: File = syn::parse2(expanded).expect("expanded tokens parse as a Rust file");
    prettyplease::unparse(&file)
}

fn expand_error(source: &str) -> String {
    let tokens: TokenStream = source.parse().expect("valid test Rust input");
    expand(tokens)
        .expect_err("macro expansion must reject invalid input")
        .to_string()
}

#[test]
fn expands_smart_defaults_and_overrides() {
    let output = render_expansion(indoc! {"
        #[derive(With)]
        pub struct HttpConfig {
            /// Request timeout.
            pub timeout: Duration,
            pub allow_private_hosts: bool,
            #[bok(bool_param)]
            pub verify_tls: bool,
            pub user_agent: Option<String>,
            #[bok(exact)]
            pub host: String,
            #[bok(iter_into)]
            pub headers: BTreeMap<String, String>,
            #[bok(skip)]
            pub internal: usize,
        }
    "});
    assert_snapshot!("with_smart_defaults_and_overrides", output);
}

#[test]
fn expands_nested_custom_prefix_and_generics() {
    let output = render_expansion(indoc! {r#"
        #[derive(With)]
        #[bok(prefix = "set_", vis = pub(crate))]
        pub struct Config<'a, T: Clone>
        where
            T: Send,
        {
            #[bok(nested)]
            pub http: HttpConfig,
            #[bok(nested)]
            pub tls: Option<TlsConfig>,
            #[bok(with = |secs: u64| Duration::from_secs(secs))]
            pub timeout: Duration,
            #[bok(rename = "tag")]
            pub r#type: &'a str,
            pub payload: T,
        }
    "#});
    assert_snapshot!("with_nested_custom_prefix_and_generics", output);
}

#[rstest]
#[case::enum_rejected(
    "pub enum Mode { Fast }",
    "`#[derive(With)]` only supports structs with named fields, not enums"
)]
#[case::tuple_struct_rejected(
    "pub struct Wrapper(pub u32);",
    "`#[derive(With)]` requires a struct with named fields; tuple structs are not supported"
)]
#[case::unit_struct_rejected(
    "pub struct Marker;",
    "`#[derive(With)]` requires a struct with named fields; unit structs have no fields"
)]
#[case::union_rejected(
    "pub union Raw { a: u32 }",
    "`#[derive(With)]` only supports structs with named fields, not unions"
)]
#[case::conflicting_into_exact(
    "pub struct Bad { #[bok(into, exact)] pub name: String }",
    "duplicate or conflicting `#[bok(into/exact)]` option"
)]
#[case::conflicting_flag_bool_param(
    "pub struct Bad { #[bok(flag, bool_param)] pub enabled: bool }",
    "duplicate or conflicting `#[bok(flag/bool_param)]` option"
)]
#[case::flag_on_non_bool(
    "pub struct Bad { #[bok(flag)] pub count: u32 }",
    "`#[bok(flag)]` and `#[bok(bool_param)]` are only valid on `bool` fields"
)]
#[case::nested_and_iter_conflict(
    "pub struct Bad { #[bok(nested, iter)] pub items: Vec<u32> }",
    "cannot combine `nested`, `iter`/`iter_into`, and `with = ...` on the same field"
)]
#[case::iter_on_non_collection(
    "pub struct Bad { #[bok(iter)] pub count: u32 }",
    "`#[bok(iter)]` / `#[bok(iter_into)]` requires a known collection type (`Vec`, `BTreeSet`, `HashSet`, `BTreeMap`, `HashMap`, etc.)"
)]
#[case::unknown_field_option(
    "pub struct Bad { #[bok(bogus)] pub count: u32 }",
    "unknown `#[bok(bogus)]` option on field"
)]
#[case::unknown_struct_option(
    "#[bok(bogus)] pub struct Bad { pub count: u32 }",
    "unknown `#[bok(bogus)]` option on struct"
)]
#[case::empty_rename(
    r#"pub struct Bad { #[bok(rename = "")] pub count: u32 }"#,
    "`rename` must not be empty"
)]
#[case::invalid_rename(
    r#"pub struct Bad { #[bok(rename = "1bad")] pub count: u32 }"#,
    "`rename` must be a valid Rust identifier stem"
)]
#[case::invalid_prefix(
    r#"#[bok(prefix = "1bad_")] pub struct Bad { pub count: u32 }"#,
    "`prefix` must be empty or a valid Rust identifier prefix"
)]
#[case::nested_with_into(
    "pub struct Bad { #[bok(nested, into)] pub child: Child }",
    "`nested` cannot be combined with `into` or `exact`"
)]
#[case::iter_with_into(
    "pub struct Bad { #[bok(iter, into)] pub items: Vec<String> }",
    "use `iter_into` instead of combining `iter` with `into` or `exact`"
)]
#[case::custom_with_exact(
    "pub struct Bad { #[bok(exact, with = |n: u32| n)] pub count: u32 }",
    "`with = ...` cannot be combined with `into` or `exact`"
)]
#[case::custom_with_untyped_param(
    "pub struct Bad { #[bok(with = |x| x)] pub count: u32 }",
    "`#[bok(with = |...| ...)]` requires explicit parameter types (e.g. `|a: T, b: U| ...`)"
)]
#[case::no_prefix_reserved_self(
    r#"#[bok(no_prefix)] pub struct Bad { #[bok(rename = "self")] pub count: u32 }"#,
    r#"cannot generate method `self` without a prefix; add a prefix or `#[bok(rename = "...")]`"#
)]
#[case::no_prefix_reserved_crate(
    r#"#[bok(no_prefix)] pub struct Bad { #[bok(rename = "crate")] pub count: u32 }"#,
    r#"cannot generate method `crate` without a prefix; add a prefix or `#[bok(rename = "...")]`"#
)]
#[case::no_prefix_reserved_underscore(
    r#"#[bok(no_prefix)] pub struct Bad { #[bok(rename = "_")] pub count: u32 }"#,
    r#"cannot generate method `_` without a prefix; add a prefix or `#[bok(rename = "...")]`"#
)]
fn rejects_invalid_inputs_with_clear_diagnostics(#[case] source: &str, #[case] expected: &str) {
    assert_eq!(expand_error(source), expected);
}
