use std::path::Path;

#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
use indoc::indoc;
use proc_macro2::{Span, TokenStream};
use rstest::rstest;

use super::super::expand;
use super::super::node::SourceFormat;
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
use super::inline_error;

#[cfg(feature = "defaults-toml")]
#[rstest]
#[case::unknown_key_suggests(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub port: u16 }"#,
    indoc! {"
        port = 80
        prot = 443
    "},
    "unknown key `prot` in `defaults.toml`; did you mean `port`?"
)]
#[case::unknown_nested_sibling_detected(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { #[bok(key = "http.port")] pub port: u16 }"#,
    indoc! {"
        [http]
        port = 80
        prot = 443
    "},
    "unknown key `http.prot` in `defaults.toml`; did you mean `port`?"
)]
#[case::missing_required_key(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub port: u16 }"#,
    "",
    "missing required defaults key `port` for field `port`"
)]
#[case::missing_section(
    r#"#[bok(file = "defaults.toml", section = "http")] pub struct Bad { pub port: u16 }"#,
    indoc! {"
        [other]
        port = 80
    "},
    "section `http` not found in `defaults.toml`"
)]
#[case::section_not_table(
    r#"#[bok(file = "defaults.toml", section = "port")] pub struct Bad { pub port: u16 }"#,
    "port = 80",
    "defaults target in `defaults.toml` must be a table or mapping"
)]
#[case::type_mismatch_string(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub port: u16 }"#,
    r#"port = "eighty""#,
    "field `port` expects u16, found string"
)]
#[case::type_mismatch_bool(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub flag: bool }"#,
    "flag = 1",
    "field `flag` expects bool, found integer"
)]
#[case::type_mismatch_float(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub ratio: f64 }"#,
    "ratio = true",
    "field `ratio` expects f64, found boolean"
)]
#[case::non_finite_float(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub ratio: f64 }"#,
    "ratio = inf",
    "field `ratio` expects a finite `f64`"
)]
#[case::f32_overflow(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub ratio: f32 }"#,
    "ratio = 1e39",
    "float `1000000000000000000000000000000000000000` for field `ratio` is out of range for `f32`"
)]
#[case::f32_underflow(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub ratio: f32 }"#,
    "ratio = 1e-50",
    "float `0.00000000000000000000000000000000000000000000000001` for field `ratio` underflows `f32`"
)]
#[case::type_mismatch_map(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub m: BTreeMap<String, u8> }"#,
    "m = [1, 2]",
    "field `m` expects BTreeMap<K, V>, found array"
)]
#[case::type_mismatch_seq(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub list: Vec<u8> }"#,
    "list = { a = 1 }",
    "field `list` expects Vec<T>, found table/mapping"
)]
#[case::type_mismatch_str_from_float(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub name: String }"#,
    "name = 1.5",
    "field `name` expects String, found float"
)]
#[case::integer_overflow(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub port: u16 }"#,
    "port = 70000",
    "integer `70000` for field `port` is out of range for `u16`"
)]
#[case::non_zero_rejects_zero(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub limit: NonZeroU16 }"#,
    "limit = 0",
    "field `limit` of type `NonZeroU16` cannot be 0"
)]
#[case::non_zero_type_mismatch(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub limit: NonZeroU16 }"#,
    r#"limit = "1""#,
    "field `limit` expects NonZeroU16, found string"
)]
#[case::invalid_duration(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub timeout: Duration }"#,
    r#"timeout = "forever""#,
    r#"invalid Duration `forever` for field `timeout`; use a suffix like `"250ms"`, `"10s"`, `"5m"`, or `"1h"`"#
)]
#[case::duration_minute_overflow(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub timeout: Duration }"#,
    r#"timeout = "9999999999999999999m""#,
    "Duration `9999999999999999999m` overflows u64 seconds"
)]
#[case::duration_hour_overflow(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub timeout: Duration }"#,
    r#"timeout = "999999999999999999h""#,
    "Duration `999999999999999999h` overflows u64 seconds"
)]
#[case::array_length_mismatch(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub ports: [u16; 2] }"#,
    "ports = [80, 443, 8080]",
    "field `ports` expects an array of length 2, found 3"
)]
#[case::const_defaults_rejects_string(
    r#"#[bok(file = "defaults.toml", const_defaults)] pub struct Bad { pub host: String }"#,
    r#"host = "localhost""#,
    "field `host` of type `String` cannot be emitted in `#[bok(const_defaults)]`; use `&'static str`/`&'static [T]` or drop `const_defaults`"
)]
#[case::const_defaults_rejects_skip_without_expr(
    r#"#[bok(file = "defaults.toml", const_defaults)] pub struct Bad { #[bok(skip)] pub id: u8 }"#,
    "",
    "`#[bok(const_defaults)]` requires an explicit `#[bok(default = <const expr>)]` on skipped or omitted fields"
)]
#[case::const_defaults_rejects_with_closure(
    r#"#[bok(file = "defaults.toml", const_defaults)] pub struct Bad { #[bok(with = |x: u8| x)] pub n: u8 }"#,
    "n = 1",
    "`#[bok(with = |...| ...)]` cannot be used with `#[bok(const_defaults)]`"
)]
#[case::with_closure_wrong_arity(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { #[bok(with = |a: u8, b: u8| a + b)] pub n: u8 }"#,
    "n = 1",
    "`#[bok(with = |raw: Type| ...)]` on `#[derive(Defaults)]` expects exactly one typed parameter"
)]
#[case::with_closure_untyped(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { #[bok(with = |x| x)] pub n: u8 }"#,
    "n = 1",
    "`#[bok(with = |raw: Type| ...)]` requires an explicit parameter type"
)]
#[case::invalid_char_empty(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub sep: char }"#,
    r#"sep = """#,
    "field `sep` expects a single character, found empty string"
)]
#[case::invalid_char_length(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub sep: char }"#,
    r#"sep = "ab""#,
    "field `sep` expects a single character, found `ab`"
)]
#[case::unsupported_field_type(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub custom: Custom }"#,
    "custom = 1",
    "unsupported field type for `custom` in `#[derive(Defaults)]`; add `#[bok(nested)]`, `#[bok(with = |raw: T| ...)]`, or `#[bok(default = ...)]`"
)]
#[case::unsupported_ref_type(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub custom: &'static u8 }"#,
    "custom = 1",
    "unsupported field type for `custom` in `#[derive(Defaults)]`; add `#[bok(nested)]`, `#[bok(with = |raw: T| ...)]`, or `#[bok(default = ...)]`"
)]
#[case::unsupported_tuple_type(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { pub pair: (u8, u8) }"#,
    "pair = [1, 2]",
    "unsupported field type for `pair` in `#[derive(Defaults)]`; add `#[bok(nested)]`, `#[bok(with = |raw: T| ...)]`, or `#[bok(default = ...)]`"
)]
#[case::empty_file(
    r#"#[bok(file = "")] pub struct Bad { pub port: u16 }"#,
    "",
    "`file` must not be empty"
)]
#[case::empty_section(
    r#"#[bok(file = "defaults.toml", section = "")] pub struct Bad { pub port: u16 }"#,
    "",
    "`section` must not be empty"
)]
#[case::empty_key(
    r#"#[bok(file = "defaults.toml")] pub struct Bad { #[bok(key = "")] pub port: u16 }"#,
    "port = 1",
    "`key` must not be empty"
)]
#[case::duplicate_file(
    r#"#[bok(file = "a.toml", file = "b.toml")] pub struct Bad { pub port: u16 }"#,
    "",
    "duplicate or conflicting `#[bok(file)]` option"
)]
#[case::duplicate_const_defaults(
    r#"#[bok(file = "a.toml", const_defaults, const_defaults)] pub struct Bad { pub port: u16 }"#,
    "",
    "duplicate or conflicting `#[bok(const_defaults)]` option"
)]
#[case::unknown_struct_option_suggests(
    r#"#[bok(file = "a.toml", sectoin = "x")] pub struct Bad { pub port: u16 }"#,
    "",
    "unknown `#[bok(sectoin)]` option on struct; did you mean `section`?"
)]
#[case::unknown_field_option_suggests(
    r#"#[bok(file = "a.toml")] pub struct Bad { #[bok(kye = "x")] pub port: u16 }"#,
    "port = 1",
    "unknown `#[bok(kye)]` option on field; did you mean `key`?"
)]
#[case::tuple_struct_rejected(
    r#"#[bok(file = "defaults.toml")] pub struct Bad(u16);"#,
    "",
    "`#[derive(Defaults)]` requires a struct with named fields; tuple structs are not supported"
)]
#[case::unit_struct_rejected(
    r#"#[bok(file = "defaults.toml")] pub struct Bad;"#,
    "",
    "`#[derive(Defaults)]` requires a struct with named fields; unit structs have no fields"
)]
#[case::enum_rejected(
    r#"#[bok(file = "defaults.toml")] pub enum Bad { A }"#,
    "",
    "`#[derive(Defaults)]` only supports structs with named fields, not enums"
)]
#[case::union_rejected(
    r#"#[bok(file = "defaults.toml")] pub union Bad { pub a: u8 }"#,
    "",
    "`#[derive(Defaults)]` only supports structs with named fields, not unions"
)]
fn rejects_invalid_toml_defaults_with_clear_diagnostics(
    #[case] source: &str,
    #[case] toml: &str,
    #[case] expected: &str,
) {
    assert_eq!(
        inline_error(source, "defaults.toml", toml, SourceFormat::Toml),
        expected
    );
}

#[cfg(feature = "defaults-yaml")]
#[rstest]
#[case::multi_doc(
    r#"#[bok(file = "defaults.yaml")] pub struct Bad { pub port: u16 }"#,
    indoc! {"
        port: 80
        ---
        port: 443
    "},
    "YAML defaults `defaults.yaml` must contain a single document"
)]
#[case::null_for_non_option(
    r#"#[bok(file = "defaults.yaml")] pub struct Bad { pub port: u16 }"#,
    "port: null",
    "field `port` expects u16, found null"
)]
#[case::non_string_yaml_key(
    r#"#[bok(file = "defaults.yaml")] pub struct Bad { pub port: u16 }"#,
    "null: 80",
    "YAML mapping keys in `defaults.yaml` must be strings"
)]
#[case::empty_yaml_missing_required(
    r#"#[bok(file = "defaults.yaml")] pub struct Bad { pub port: u16 }"#,
    "",
    "missing required defaults key `port` for field `port`"
)]
fn rejects_invalid_yaml_defaults(#[case] source: &str, #[case] yaml: &str, #[case] expected: &str) {
    assert_eq!(
        inline_error(source, "defaults.yaml", yaml, SourceFormat::Yaml),
        expected
    );
}

#[rstest]
#[case::toml("toml", Ok(SourceFormat::Toml))]
#[case::yaml("yaml", Ok(SourceFormat::Yaml))]
#[case::yml("yml", Ok(SourceFormat::Yaml))]
#[case::json("json", Ok(SourceFormat::Yaml))]
#[case::bad("xml", Err("unsupported `format` `xml`; expected `toml` or `yaml`"))]
fn parses_explicit_source_format(#[case] raw: &str, #[case] expected: Result<SourceFormat, &str>) {
    let actual = SourceFormat::from_name(raw, Span::call_site()).map_err(|err| err.to_string());
    assert_eq!(actual, expected.map_err(str::to_owned));
}

#[rstest]
#[case::toml("a.toml", Ok(SourceFormat::Toml))]
#[case::yaml("a.yaml", Ok(SourceFormat::Yaml))]
#[case::yml("a.yml", Ok(SourceFormat::Yaml))]
#[case::json("a.json", Ok(SourceFormat::Yaml))]
#[case::bad_ext(
    "a.ini",
    Err(r#"cannot infer format from extension `.ini`; pass `#[bok(format = "toml")]` or `#[bok(format = "yaml")]`"#)
)]
#[case::no_ext(
    "defaults",
    Err(r#"cannot infer format from path without an extension; pass `#[bok(format = "toml")]` or `#[bok(format = "yaml")]`"#)
)]
fn detects_format_from_file_extension(
    #[case] path: &str,
    #[case] expected: Result<SourceFormat, &str>,
) {
    let actual =
        SourceFormat::detect(Path::new(path), Span::call_site()).map_err(|err| err.to_string());
    assert_eq!(actual, expected.map_err(str::to_owned));
}

#[test]
fn rejects_missing_file_attribute() {
    let tokens: TokenStream = "pub struct Bad { pub port: u16 }"
        .parse()
        .expect("valid test input");
    let err = expand(tokens)
        .expect_err("missing file must fail")
        .to_string();
    assert_eq!(
        err,
        r#"`#[derive(Defaults)]` requires `#[bok(file = "path/to/defaults.toml")]`"#
    );
}
