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
            #[bok(iter)]
            pub headers: BTreeMap<String, String>,
            #[bok(iter, exact)]
            pub ports: Vec<u16>,
            #[bok(with(skip))]
            pub internal: usize,
        }
    "});
    assert_snapshot!("with_smart_defaults_and_overrides", output);
}

#[test]
fn expands_nested_custom_prefix_and_generics() {
    let output = render_expansion(indoc! {r#"
        #[derive(With)]
        #[bok(with(prefix = "set_"), vis = pub(crate))]
        pub struct Config<'a, T: Clone>
        where
            T: Send,
        {
            #[bok(nested)]
            pub http: HttpConfig,
            #[bok(nested)]
            pub tls: Option<TlsConfig>,
            #[bok(map = |secs: u64| Duration::from_secs(secs))]
            pub timeout: Duration,
            #[bok(with(rename = "tag"))]
            pub r#type: &'a str,
            #[bok(with(no_prefix))]
            pub payload: T,
        }
    "#});
    assert_snapshot!("with_nested_custom_prefix_and_generics", output);
}

#[test]
fn expands_const_struct_nested_accumulators_conversions_and_on_rules() {
    let const_out = render_expansion(indoc! {r#"
        #[deprecated(since = "0.0.1", note = "use NextConst")]
        #[derive(With)]
        #[bok(const)]
        pub struct ConstWith {
            pub port: u16,
            pub tls: bool,
            pub tag: Option<&'static str>,
        }
    "#});
    assert_snapshot!("with_const_and_deprecated", const_out);

    let per_field_const = render_expansion(indoc! {"
        #[derive(With)]
        pub struct MixedConstWith {
            pub label: String,
            #[bok(with(const))]
            pub mask: char,
            #[bok(with(const, no_prefix))]
            pub port: u16,
        }
    "});
    assert_snapshot!("with_per_field_const", per_field_const);

    let struct_const_opt_out = render_expansion(indoc! {"
        #[derive(With)]
        #[bok(const)]
        pub struct OptOutConstWith {
            pub port: u16,
            #[bok(with(no_const))]
            pub host: String,
        }
    "});
    assert_snapshot!("with_struct_const_field_opt_out", struct_const_opt_out);

    let accums_out = render_expansion(indoc! {r#"
        #[derive(With)]
        #[bok(nested, on(String, exact))]
        pub struct ExtraAccums {
            pub child: Child,
            pub opt_child: Option<Child>,
            #[bok(no_nested)]
            pub label: String,
            #[bok(no_nested, each = "add_port")]
            pub ports: Vec<u16>,
            #[bok(no_nested, each = "add_tag", into)]
            pub tags: BTreeSet<String>,
            #[bok(no_nested, each = "put_num", exact)]
            pub nums: BTreeMap<u8, u16>,
            #[bok(no_nested, each = "header")]
            pub headers: BTreeMap<String, String>,
            pub quiet: bool,
        }
    "#});
    assert_snapshot!("with_parity_extras_and_accumulators", accums_out);

    let convs_out = render_expansion(indoc! {r"
        #[derive(With)]
        pub struct ExtraConversions {
            #[bok(iter)]
            pub list: Vec<u8>,
            #[bok(into)]
            pub from_val: String,
            #[bok(try_into)]
            pub small: u8,
            #[bok(from_str)]
            pub parsed: u16,
            #[bok(clone)]
            pub cloned: String,
            #[bok(map = |raw: &str| -> Result<u16, ParseIntError> { raw.parse() })]
            pub opt_checked: Option<u16>,
            #[bok(map = |raw: &str| -> Result<u16, ParseIntError> { raw.parse() })]
            pub stored_res: Result<u16, ParseIntError>,
        }
    "});
    assert_snapshot!("with_conversions_and_results", convs_out);
}

#[test]
fn expands_with_field_selection() {
    let only_named = render_expansion(indoc! {"
        #[derive(With)]
        #[bok(with(only(mask, port)))]
        pub struct Selected {
            pub host: String,
            #[bok(with(const))]
            pub mask: char,
            pub port: u16,
        }
    "});
    assert_snapshot!("with_selection_only_named", only_named);

    let only_marked = render_expansion(indoc! {"
        #[derive(With)]
        #[bok(with(only))]
        pub struct Marked {
            pub host: String,
            #[bok(with)]
            pub port: u16,
        }
    "});
    assert_snapshot!("with_selection_only_marked", only_marked);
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
#[case::empty_rename(r#"pub struct Bad { #[bok(with(rename = ""))] pub count: u32 }"#)]
#[case::invalid_rename(r#"pub struct Bad { #[bok(with(rename = "1bad"))] pub count: u32 }"#)]
#[case::invalid_prefix(r#"#[bok(with(prefix = "1bad_"))] pub struct Bad { pub count: u32 }"#)]
#[case::empty_prefix(r#"#[bok(with(prefix = ""))] pub struct Bad { pub count: u32 }"#)]
#[case::unscoped_prefix(r#"#[bok(prefix = "set_")] pub struct Bad { pub count: u32 }"#)]
#[case::unscoped_field_prefix(r#"pub struct Bad { #[bok(prefix = "set_")] pub count: u32 }"#)]
#[case::unscoped_skip("pub struct Bad { #[bok(skip)] pub count: u32 }")]
#[case::unscoped_rename(r#"pub struct Bad { #[bok(rename = "n")] pub count: u32 }"#)]
#[case::nested_with_into("pub struct Bad { #[bok(nested, into)] pub child: Child }")]
#[case::custom_map_exact("pub struct Bad { #[bok(exact, map = |n: u32| n)] pub count: u32 }")]
#[case::custom_map_untyped_param("pub struct Bad { #[bok(map = |x| x)] pub count: u32 }")]
#[case::custom_map_rejects_path("pub struct Bad { #[bok(map = FromStr::from_str)] pub n: u16 }")]
#[case::no_prefix_reserved_self(
    r#"#[bok(with(no_prefix))] pub struct Bad { #[bok(with(rename = "self"))] pub count: u32 }"#
)]
#[case::no_prefix_reserved_crate(
    r#"#[bok(with(no_prefix))] pub struct Bad { #[bok(with(rename = "crate"))] pub count: u32 }"#
)]
#[case::no_prefix_reserved_underscore(
    r#"#[bok(with(no_prefix))] pub struct Bad { #[bok(with(rename = "_"))] pub count: u32 }"#
)]
#[case::const_rejects_heap_field("#[bok(const)] pub struct Bad { pub host: String }")]
#[case::per_field_const_rejects_heap_field(
    "pub struct Bad { #[bok(with(const))] pub host: String }"
)]
#[case::const_rejects_nested("#[bok(const)] pub struct Bad { #[bok(nested)] pub c: C }")]
#[case::const_rejects_each(
    r#"#[bok(const)] pub struct Bad { #[bok(each = "add")] pub xs: Vec<u8> }"#
)]
#[case::each_on_non_collection_rejected(r#"pub struct Bad { #[bok(each = "add")] pub n: u8 }"#)]
#[case::duplicate_scoped_prefix(
    r#"#[bok(with(prefix = "a_", prefix = "b_"))] pub struct Bad { pub x: u8 }"#
)]
fn rejects_invalid_inputs_with_clear_diagnostics(#[context] ctx: Context, #[case] source: &str) {
    let err = expand_error(source);
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(err));
}
