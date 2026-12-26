use indoc::indoc;
use insta::assert_snapshot;
use proc_macro2::TokenStream;
use rstest::rstest;
use syn::{File, parse2};

use super::expand;

fn render_expansion(source: &str) -> String {
    let tokens: TokenStream = source.parse().expect("valid test Rust input");
    let expanded = expand(tokens).expect("macro expansion succeeds");
    let file: File = parse2(expanded).expect("expanded tokens parse as a Rust file");
    prettyplease::unparse(&file)
}

fn expand_error(source: &str) -> String {
    let tokens: TokenStream = source.parse().expect("valid test Rust input");
    expand(tokens)
        .expect_err("macro expansion must reject invalid input")
        .to_string()
}

#[test]
fn expands_smart_borrowed_views_and_overrides() {
    let output = render_expansion(indoc! {"
        #[derive(Getters)]
        pub struct Config<'a> {
            /// Request timeout.
            timeout: Duration,
            host: String,
            ca_bundle: PathBuf,
            ports: Vec<u16>,
            user_agent: Option<String>,
            retries: Option<u8>,
            label: &'a str,
            #[bok(copy)] mode: OutputFormat,
            #[bok(ref)] raw_host: String,
            #[bok(deref)] boxed: Box<str>,
            #[bok(mut)] headers: BTreeMap<String, String>,
            #[bok(skip)] secret: String,
        }
    "});
    assert_snapshot!("getters_smart_views_and_overrides", output);
}

#[test]
fn expands_scoped_options_custom_prefix_and_mut_opt_out() {
    let output = render_expansion(indoc! {r#"
        #[derive(Getters)]
        #[bok(mut, with(prefix = "set_"), getters(vis = pub(crate)), defaults(file = "cfg.toml"))]
        pub struct Record<T> {
            #[bok(no_mut)]
            id: u64,
            #[bok(getters(rename = "tag"))]
            r#type: String,
            #[bok(getters(skip))]
            hidden: usize,
            payload: T,
        }
    "#});
    assert_snapshot!("getters_scoped_mut_and_visibility", output);
}

#[rstest]
#[case::enum_rejected(
    "pub enum Mode { Fast }",
    "`#[derive(Getters)]` only supports structs with named fields, not enums"
)]
#[case::tuple_struct_rejected(
    "pub struct Wrapper(pub u32);",
    "`#[derive(Getters)]` requires a struct with named fields; tuple structs are not supported"
)]
#[case::unit_struct_rejected(
    "pub struct Marker;",
    "`#[derive(Getters)]` requires a struct with named fields; unit structs have no fields"
)]
#[case::union_rejected(
    "pub union Raw { a: u32 }",
    "`#[derive(Getters)]` only supports structs with named fields, not unions"
)]
#[case::conflicting_copy_ref(
    "pub struct Bad { #[bok(copy, ref)] pub count: u32 }",
    "duplicate or conflicting `#[bok(copy/ref/deref/exact)]` option"
)]
#[case::conflicting_mut_no_mut(
    "pub struct Bad { #[bok(mut, no_mut)] pub count: u32 }",
    "duplicate or conflicting `#[bok(mut/no_mut)]` option"
)]
#[case::conflicting_struct_copy_deref(
    "#[bok(copy, deref)] pub struct Bad { pub count: u32 }",
    "duplicate or conflicting `#[bok(copy/ref/deref/exact)]` option"
)]
#[case::conflicting_struct_mut_no_mut(
    "#[bok(mut, no_mut)] pub struct Bad { pub count: u32 }",
    "duplicate or conflicting `#[bok(mut/no_mut)]` option"
)]
#[case::reserved_bare_self_stem(
    r#"pub struct Bad { #[bok(rename = "self")] pub count: u32 }"#,
    r#"cannot generate method `self` without a prefix; add a prefix or `#[bok(rename = "...")]`"#
)]
#[case::reserved_bare_super_stem(
    r#"pub struct Bad { #[bok(rename = "super")] pub count: u32 }"#,
    r#"cannot generate method `super` without a prefix; add a prefix or `#[bok(rename = "...")]`"#
)]
#[case::reserved_bare_self_type_stem(
    r#"pub struct Bad { #[bok(rename = "Self")] pub count: u32 }"#,
    r#"cannot generate method `Self` without a prefix; add a prefix or `#[bok(rename = "...")]`"#
)]
#[case::typo_option_suggests(
    "pub struct Bad { #[bok(derefx)] pub count: u32 }",
    "unknown `#[bok(derefx)]` option on field; did you mean `deref`?"
)]
fn rejects_invalid_inputs_with_clear_diagnostics(#[case] source: &str, #[case] expected: &str) {
    assert_eq!(expand_error(source), expected);
}
