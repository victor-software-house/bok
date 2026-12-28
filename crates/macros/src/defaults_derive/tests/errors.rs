use std::path::Path;

#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
use indoc::indoc;
use insta::assert_snapshot;
use proc_macro2::{Span, TokenStream};
use rstest::{Context, rstest};

#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
use super::inline_error;
use crate::defaults_derive::expand;
use crate::defaults_derive::node::SourceFormat;
use crate::snapshot_case_settings;

#[cfg(feature = "defaults-toml")]
#[rstest]
#[case::unknown_key_suggests(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub port: u16 }"#,
    indoc! {"
        port = 80
        prot = 443
    "}
)]
#[case::unknown_nested_sibling_detected(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { #[bok(key = "http.port")] pub port: u16 }"#,
    indoc! {"
        [http]
        port = 80
        prot = 443
    "}
)]
#[case::missing_required_key(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub port: u16 }"#,
    ""
)]
#[case::missing_section(
    r#"#[bok(file = "defaults.toml", section = "http")] pub struct Bad { pub port: u16 }"#,
    indoc! {"
        [other]
        port = 80
    "}
)]
#[case::section_not_table(
    r#"#[bok(file = "defaults.toml", section = "port")] pub struct Bad { pub port: u16 }"#,
    "port = 80"
)]
#[case::type_mismatch_string(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub port: u16 }"#,
    r#"port = "eighty""#
)]
#[case::type_mismatch_bool(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub flag: bool }"#,
    "flag = 1"
)]
#[case::type_mismatch_float(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub ratio: f64 }"#,
    "ratio = true"
)]
#[case::non_finite_float(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub ratio: f64 }"#,
    "ratio = inf"
)]
#[case::f32_overflow(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub ratio: f32 }"#,
    "ratio = 1e39"
)]
#[case::f32_underflow(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub ratio: f32 }"#,
    "ratio = 1e-50"
)]
#[case::type_mismatch_map(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub m: BTreeMap<String, u8> }"#,
    "m = [1, 2]"
)]
#[case::type_mismatch_seq(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub list: Vec<u8> }"#,
    "list = { a = 1 }"
)]
#[case::type_mismatch_str_from_float(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub name: String }"#,
    "name = 1.5"
)]
#[case::integer_overflow(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub port: u16 }"#,
    "port = 70000"
)]
#[case::non_zero_rejects_zero(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub limit: NonZeroU16 }"#,
    "limit = 0"
)]
#[case::non_zero_type_mismatch(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub limit: NonZeroU16 }"#,
    r#"limit = "1""#
)]
#[case::invalid_duration(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub timeout: Duration }"#,
    r#"timeout = "forever""#
)]
#[case::duration_minute_overflow(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub timeout: Duration }"#,
    r#"timeout = "9999999999999999999m""#
)]
#[case::duration_hour_overflow(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub timeout: Duration }"#,
    r#"timeout = "999999999999999999h""#
)]
#[case::array_length_mismatch(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub ports: [u16; 2] }"#,
    "ports = [80, 443, 8080]"
)]
#[case::const_rejects_string(
    r#"#[bok(file = "defaults.toml", const)] pub struct Bad { pub host: String }"#,
    r#"host = "localhost""#
)]
#[case::const_rejects_skip_without_expr(
    r#"#[bok(file = "defaults.toml", const)] pub struct Bad { #[bok(defaults(skip))] pub id: u8 }"#,
    ""
)]
#[case::const_rejects_map_closure(
    r#"#[bok(file = "defaults.toml", const)] pub struct Bad { #[bok(map = |x: u8| x)] pub n: u8 }"#,
    "n = 1"
)]
#[case::const_rejects_inline_default(
    r#"#[bok(file = "defaults.toml", const)] pub struct Bad { #[bok(inline(default))] pub row: Row }"#,
    "row = { a = 1 }"
)]
#[case::inline_rejects_non_table(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { #[bok(inline)] pub row: Row }"#,
    "row = 42"
)]
#[case::inline_slice_rejects_non_array(
    r#"#[bok(file = "defaults.toml", const)] pub struct Bad { #[bok(inline)] pub rows: &'static [Row] }"#,
    "rows = 42"
)]
#[case::inline_bad_field_ident(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { #[bok(inline)] pub row: Row }"#,
    r#"row = { "bad-key" = 1 }"#
)]
#[case::map_closure_wrong_arity(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { #[bok(map = |a: u8, b: u8| a + b)] pub n: u8 }"#,
    "n = 1"
)]
#[case::map_closure_untyped(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { #[bok(map = |x| x)] pub n: u8 }"#,
    "n = 1"
)]
#[case::invalid_char_empty(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub sep: char }"#,
    r#"sep = """#
)]
#[case::invalid_char_length(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub sep: char }"#,
    r#"sep = "ab""#
)]
#[case::unsupported_field_type(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub custom: Custom }"#,
    "custom = 1"
)]
#[case::unsupported_ref_type(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub custom: &'static u8 }"#,
    "custom = 1"
)]
#[case::unsupported_tuple_type(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub pair: (u8, u8) }"#,
    "pair = [1, 2]"
)]
#[case::empty_file(r#"#[bok(file = "")] pub struct Bad { pub port: u16 }"#, "")]
#[case::empty_section(
    r#"#[bok(file = "defaults.toml", section = "")] pub struct Bad { pub port: u16 }"#,
    ""
)]
#[case::empty_key(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { #[bok(key = "")] pub port: u16 }"#,
    "port = 1"
)]
#[case::duplicate_file(
    r#"#[bok(file = "a.toml", file = "b.toml")] pub struct Bad { pub port: u16 }"#,
    ""
)]
#[case::duplicate_const(
    r#"#[bok(file = "a.toml", const, no_const)] pub struct Bad { pub port: u16 }"#,
    ""
)]
#[case::unknown_struct_option_suggests(
    r#"#[bok(file = "a.toml", sectoin = "x")] pub struct Bad { pub port: u16 }"#,
    ""
)]
#[case::unknown_field_option_suggests(
    r#"#[bok(file = "a.toml")] pub struct Bad { #[bok(kye = "x")] pub port: u16 }"#,
    "port = 1"
)]
#[case::tuple_struct_rejected(r#"#[bok(file = "defaults.toml")] pub struct Bad(u16);"#, "")]
#[case::unit_struct_rejected(r#"#[bok(file = "defaults.toml")] pub struct Bad;"#, "")]
#[case::enum_rejected(r#"#[bok(file = "defaults.toml")] pub enum Bad { A }"#, "")]
#[case::union_rejected(r#"#[bok(file = "defaults.toml")] pub union Bad { pub a: u8 }"#, "")]
#[case::preset_multiple_defaults(
    r#"#[bok(defaults(file = "defaults.toml", preset(section = "a", default), preset(section = "b", default)))] pub struct Bad { pub port: u16 }"#,
    indoc! {"
        [a]
        port = 1
        [b]
        port = 2
    "}
)]
#[case::preset_duplicate_fn_name(
    r#"#[bok(defaults(file = "defaults.toml", preset(section = "a"), preset(section = "a")))] pub struct Bad { pub port: u16 }"#,
    indoc! {"
        [a]
        port = 1
    "}
)]
#[case::preset_duplicate_const_name(
    r#"#[bok(defaults(file = "defaults.toml", const, preset(section = "a", const_name = "DUP"), preset(section = "b", const_name = "DUP")))] pub struct Bad { pub port: u16 }"#,
    indoc! {"
        [a]
        port = 1
        [b]
        port = 2
    "}
)]
#[case::preset_conflicts_with_outer_section(
    r#"#[bok(defaults(file = "defaults.toml", section = "a", preset(section = "b")))] pub struct Bad { pub port: u16 }"#,
    indoc! {"
        [a]
        port = 1
        [b]
        port = 2
    "}
)]
#[case::preset_missing_file(
    r#"#[bok(defaults(preset(section = "a")))] pub struct Bad { pub port: u16 }"#,
    ""
)]
#[case::preset_missing_section_and_fn_name(
    r#"#[bok(defaults(file = "defaults.toml", preset()))] pub struct Bad { pub port: u16 }"#,
    "port = 1"
)]
#[case::preset_unscoped_rejected(
    r#"#[bok(file = "defaults.toml", preset(section = "a"))] pub struct Bad { pub port: u16 }"#,
    indoc! {"
        [a]
        port = 1
    "}
)]
fn rejects_invalid_toml_defaults_with_clear_diagnostics(
    #[context] ctx: Context,
    #[case] source: &str,
    #[case] toml: &str,
) {
    let err = inline_error(source, "defaults.toml", toml, SourceFormat::Toml);
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(err));
}

#[cfg(feature = "defaults-yaml")]
#[rstest]
#[case::multi_doc(
    r#"#[bok(file = "defaults.yaml")] pub struct Bad { pub port: u16 }"#,
    indoc! {"
        port: 80
        ---
        port: 443
    "}
)]
#[case::null_for_non_option(
    r#"#[bok(file = "defaults.yaml")] pub struct Bad { pub port: u16 }"#,
    "port: null"
)]
#[case::non_string_yaml_key(
    r#"#[bok(file = "defaults.yaml")] pub struct Bad { pub port: u16 }"#,
    "null: 80"
)]
#[case::empty_yaml_missing_required(
    r#"#[bok(file = "defaults.yaml")] pub struct Bad { pub port: u16 }"#,
    ""
)]
fn rejects_invalid_yaml_defaults(
    #[context] ctx: Context,
    #[case] source: &str,
    #[case] yaml: &str,
) {
    let err = inline_error(source, "defaults.yaml", yaml, SourceFormat::Yaml);
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(err));
}

#[rstest]
#[case::toml("toml", SourceFormat::Toml)]
#[case::yaml("yaml", SourceFormat::Yaml)]
#[case::yml("yml", SourceFormat::Yaml)]
#[case::json("json", SourceFormat::Yaml)]
fn parses_explicit_source_format(#[case] raw: &str, #[case] expected: SourceFormat) {
    let actual = SourceFormat::from_name(raw, Span::call_site()).expect("known source format");
    assert_eq!(actual, expected);
}

#[rstest]
#[case::bad_format("xml")]
fn rejects_unknown_source_format(#[context] ctx: Context, #[case] raw: &str) {
    let err = SourceFormat::from_name(raw, Span::call_site())
        .expect_err("unknown format must fail")
        .to_string();
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(err));
}

#[rstest]
#[case::toml("a.toml", SourceFormat::Toml)]
#[case::yaml("a.yaml", SourceFormat::Yaml)]
#[case::yml("a.yml", SourceFormat::Yaml)]
#[case::json("a.json", SourceFormat::Yaml)]
fn detects_format_from_file_extension(#[case] path: &str, #[case] expected: SourceFormat) {
    let actual = SourceFormat::detect(Path::new(path), Span::call_site()).expect("known ext");
    assert_eq!(actual, expected);
}

#[rstest]
#[case::bad_ext("a.ini")]
#[case::no_ext("defaults")]
fn rejects_unrecognized_file_extensions(#[context] ctx: Context, #[case] path: &str) {
    let err = SourceFormat::detect(Path::new(path), Span::call_site())
        .expect_err("unrecognized extension must fail")
        .to_string();
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(err));
}

#[rstest]
fn rejects_missing_file_attribute() {
    let tokens: TokenStream = "pub struct Bad { pub port: u16 }"
        .parse()
        .expect("valid test input");
    let err = expand(tokens)
        .expect_err("missing file must fail")
        .to_string();
    assert_snapshot!(
        err,
        @r#"`#[derive(Defaults)]` requires `#[bok(file = "path/to/defaults.toml")]`"#
    );
}
