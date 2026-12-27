use indoc::indoc;
use insta::assert_snapshot;
use proc_macro2::TokenStream;
use rstest::{Context, rstest};
use syn::File;

use super::expand;
use crate::snapshot_case_settings;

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

#[test]
fn expands_const_fn_struct_nested_accumulators_well_known_with_and_on_rules() {
    let const_out = render_expansion(indoc! {r#"
        #[deprecated(since = "0.0.1", note = "use NextConst")]
        #[derive(With)]
        #[bok(const_fn)]
        pub struct ConstWith {
            pub port: u16,
            pub tls: bool,
            pub tag: Option<&'static str>,
        }
    "#});
    assert_snapshot!("with_const_fn_and_deprecated", const_out);

    let accums_out = render_expansion(indoc! {r#"
        #[derive(With)]
        #[bok(nested, on(String, exact))]
        pub struct ExtraAccums {
            pub child: Child,
            pub opt_child: Option<Child>,
            #[bok(no_nested)]
            pub label: String,
            #[bok(no_nested, push = "add_port")]
            pub ports: Vec<u16>,
            #[bok(no_nested, push_into = "add_tag")]
            pub tags: BTreeSet<String>,
            #[bok(no_nested, insert = "put_num")]
            pub nums: BTreeMap<u8, u16>,
            #[bok(no_nested, insert_into = "header")]
            pub headers: BTreeMap<String, String>,
            #[bok(no_bool_setter)]
            pub quiet: bool,
        }
    "#});
    assert_snapshot!("with_parity_extras_and_accumulators", accums_out);

    let paths_out = render_expansion(indoc! {r"
        #[derive(With)]
        pub struct ExtraWithPaths {
            #[bok(with = FromIterator::from_iter)]
            pub list: Vec<u8>,
            #[bok(with = From::from)]
            pub from_val: String,
            #[bok(with = TryFrom::try_from)]
            pub small: u8,
            #[bok(with = FromStr::from_str)]
            pub parsed: u16,
            #[bok(with = Clone::clone)]
            pub cloned: String,
            #[bok(with = |raw: &str| -> Result<u16, ParseIntError> { raw.parse() })]
            pub opt_checked: Option<u16>,
            #[bok(with = |raw: &str| -> Result<u16, ParseIntError> { raw.parse() })]
            pub stored_res: Result<u16, ParseIntError>,
        }
    "});
    assert_snapshot!("with_well_known_paths_and_results", paths_out);
}

#[rstest]
#[case::enum_rejected("pub enum Mode { Fast }")]
#[case::tuple_struct_rejected("pub struct Wrapper(pub u32);")]
#[case::unit_struct_rejected("pub struct Marker;")]
#[case::union_rejected("pub union Raw { a: u32 }")]
#[case::conflicting_into_exact("pub struct Bad { #[bok(into, exact)] pub name: String }")]
#[case::conflicting_flag_bool_param(
    "pub struct Bad { #[bok(flag, bool_param)] pub enabled: bool }"
)]
#[case::flag_on_non_bool("pub struct Bad { #[bok(flag)] pub count: u32 }")]
#[case::nested_and_iter_conflict("pub struct Bad { #[bok(nested, iter)] pub items: Vec<u32> }")]
#[case::iter_on_non_collection("pub struct Bad { #[bok(iter)] pub count: u32 }")]
#[case::unknown_field_option("pub struct Bad { #[bok(bogus)] pub count: u32 }")]
#[case::unknown_struct_option("#[bok(bogus)] pub struct Bad { pub count: u32 }")]
#[case::empty_rename(r#"pub struct Bad { #[bok(rename = "")] pub count: u32 }"#)]
#[case::invalid_rename(r#"pub struct Bad { #[bok(rename = "1bad")] pub count: u32 }"#)]
#[case::invalid_prefix(r#"#[bok(prefix = "1bad_")] pub struct Bad { pub count: u32 }"#)]
#[case::nested_with_into("pub struct Bad { #[bok(nested, into)] pub child: Child }")]
#[case::iter_with_into("pub struct Bad { #[bok(iter, into)] pub items: Vec<String> }")]
#[case::custom_with_exact("pub struct Bad { #[bok(exact, with = |n: u32| n)] pub count: u32 }")]
#[case::custom_with_untyped_param("pub struct Bad { #[bok(with = |x| x)] pub count: u32 }")]
#[case::no_prefix_reserved_self(
    r#"#[bok(no_prefix)] pub struct Bad { #[bok(rename = "self")] pub count: u32 }"#
)]
#[case::no_prefix_reserved_crate(
    r#"#[bok(no_prefix)] pub struct Bad { #[bok(rename = "crate")] pub count: u32 }"#
)]
#[case::no_prefix_reserved_underscore(
    r#"#[bok(no_prefix)] pub struct Bad { #[bok(rename = "_")] pub count: u32 }"#
)]
#[case::const_fn_rejects_heap_field("#[bok(const_fn)] pub struct Bad { pub host: String }")]
#[case::const_fn_rejects_nested("#[bok(const_fn)] pub struct Bad { #[bok(nested)] pub c: C }")]
#[case::const_fn_rejects_push(
    r#"#[bok(const_fn)] pub struct Bad { #[bok(push = "add")] pub xs: Vec<u8> }"#
)]
#[case::push_on_map_rejected(
    r#"pub struct Bad { #[bok(push = "add")] pub map: BTreeMap<String, String> }"#
)]
#[case::insert_on_vec_rejected(r#"pub struct Bad { #[bok(insert = "put")] pub xs: Vec<u8> }"#)]
#[case::push_on_non_collection_rejected(r#"pub struct Bad { #[bok(push = "add")] pub n: u8 }"#)]
#[case::conflicting_top_and_scoped_prefix(
    r#"#[bok(prefix = "a_", with(prefix = "b_"))] pub struct Bad { pub x: u8 }"#
)]
fn rejects_invalid_inputs_with_clear_diagnostics(#[context] ctx: Context, #[case] source: &str) {
    let err = expand_error(source);
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(err));
}
