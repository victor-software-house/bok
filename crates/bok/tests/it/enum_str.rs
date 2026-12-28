use core::str::FromStr;
use std::collections::BTreeMap;

use bok::{CaseSensitivity, EnumStr, ParseEnumError, UserEnumFormatter};
use insta::{assert_debug_snapshot, assert_snapshot};
use rstest::{Context, rstest};

use crate::common::case_settings;

mod custom_serde {
    pub(super) use ::serde::*;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumStr)]
enum OutputFormat {
    Json,
    #[bok(alias = "yml", alias = "YAML")]
    Yaml,
    #[bok(rename = "ndjson")]
    JsonLines,
    Http2Stream,
}

#[derive(Clone, Debug, PartialEq, Eq, EnumStr)]
#[bok(rename_all = "snake_case", case_insensitive, no_copy)]
enum LogLevel {
    HTTPTrace,
    #[bok(alias = "warn")]
    Warning,
    IoError,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumStr)]
#[bok(rename_all = "SCREAMING_SNAKE_CASE", no_from_str)]
enum EnvKey {
    ApiToken,
    MaxRetries,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumStr)]
#[bok(rename_all = "camelCase", no_display)]
enum WireMode {
    FastPath,
    DirectIo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumStr)]
#[bok(rename_all = "PascalCase")]
enum PascalMode {
    DarkBlue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumStr)]
#[bok(rename_all = "SCREAMING-KEBAB-CASE")]
enum HeaderMode {
    ContentLength,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumStr)]
#[bok(rename_all = "lowercase")]
enum LowerMode {
    DarkBlue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumStr)]
#[bok(rename_all = "UPPERCASE")]
enum UpperMode {
    DarkBlue,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumStr)]
#[bok(rename_all = "lowercase")]
enum CopyProvider {
    Exa,
    DuckDuckGo,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, EnumStr)]
#[bok(trim, case_insensitive, serde)]
enum OffsetEncoding {
    #[bok(rename = "utf-8", aliases("utf8", "u8"))]
    Utf8,
    #[default]
    #[bok(rename = "utf-16", alias = "utf16")]
    Utf16,
    #[bok(rename = "utf-32", alias = "utf32")]
    Utf32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumStr)]
#[bok(rename_all = "lowercase", serialize, serde_crate = custom_serde)]
enum SerializeOnlyTarget {
    Macos,
    Linux,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumStr)]
#[bok(rename_all = "PascalCase", deserialize, no_from_str)]
enum DeserializeOnlyEnv {
    Production,
    Development,
}

#[derive(Clone, Debug, PartialEq, Eq, EnumStr)]
#[bok(no_copy, serde)]
enum EmptyNonCopySerde {}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CustomParseErr(String);

impl From<ParseEnumError> for CustomParseErr {
    fn from(err: ParseEnumError) -> Self {
        Self(err.to_string())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumStr)]
#[bok(trim, case_insensitive, err = CustomParseErr)]
enum TrimmedMode {
    #[bok(alias = "f")]
    Fast,
    #[bok(alias = "s")]
    Safe,
}

#[deprecated(since = "0.0.1", note = "use TrimmedMode instead")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumStr)]
#[bok(serde)]
enum DeprecatedEnumTarget {
    Alpha,
    Beta,
}

const CONST_JSON: &str = OutputFormat::Json.as_str();
const CONST_COPY: &str = CopyProvider::DuckDuckGo.as_str();
const CONST_SENSITIVE: Option<OutputFormat> = OutputFormat::parse_str("yml");
const CONST_INSENSITIVE: Option<TrimmedMode> = TrimmedMode::parse_str("  FAST\t");
const CONST_MISS: Option<TrimmedMode> = TrimmedMode::parse_str("slow");

#[rstest]
fn exposes_const_as_str_variants_names_and_display() {
    assert_eq!(CONST_JSON, "json");
    assert_eq!(
        OutputFormat::VARIANTS,
        &[
            OutputFormat::Json,
            OutputFormat::Yaml,
            OutputFormat::JsonLines,
            OutputFormat::Http2Stream,
        ]
    );
    assert_eq!(
        OutputFormat::NAMES,
        &["json", "yaml", "ndjson", "http2-stream"]
    );
    assert_eq!(
        OutputFormat::ALL_NAMES,
        &["json", "yaml", "yml", "YAML", "ndjson", "http2-stream"]
    );
    assert_eq!(
        (
            OutputFormat::Http2Stream.to_string(),
            OutputFormat::JsonLines.as_ref()
        ),
        (String::from("http2-stream"), "ndjson")
    );
}

#[rstest]
#[case::canonical("json", Ok(OutputFormat::Json))]
#[case::alias_yml("yml", Ok(OutputFormat::Yaml))]
#[case::alias_upper("YAML", Ok(OutputFormat::Yaml))]
#[case::renamed("ndjson", Ok(OutputFormat::JsonLines))]
#[case::acronyms_and_digits("http2-stream", Ok(OutputFormat::Http2Stream))]
#[case::wrong_case(
    "JSON",
    Err(ParseEnumError::for_input(
        "OutputFormat",
        "JSON",
        OutputFormat::NAMES,
        CaseSensitivity::Sensitive
    ))
)]
#[case::typo(
    "jsno",
    Err(ParseEnumError::for_input(
        "OutputFormat",
        "jsno",
        OutputFormat::NAMES,
        CaseSensitivity::Sensitive
    ))
)]
#[case::unknown(
    "toml",
    Err(ParseEnumError::for_input(
        "OutputFormat",
        "toml",
        OutputFormat::NAMES,
        CaseSensitivity::Sensitive
    ))
)]
fn parses_default_kebab_case_and_aliases(
    #[case] input: &str,
    #[case] expected: Result<OutputFormat, ParseEnumError>,
) {
    assert_eq!(OutputFormat::from_str(input), expected);
}

#[rstest]
#[case::unknown("toml", None)]
#[case::typo("jsno", Some("json"))]
fn formats_parse_error_with_default_and_user_formatters(
    #[context] ctx: Context,
    #[case] input: &str,
    #[case] expected_hint: Option<&str>,
) {
    let err = OutputFormat::from_str(input).expect_err("invalid format must fail");
    assert_eq!(err.suggestion(), expected_hint);
    let rendered = (
        err.to_string(),
        err.display_with(&UserEnumFormatter).to_string(),
    );
    case_settings(&ctx).bind(|| assert_debug_snapshot!(rendered));
}

#[rstest]
#[case::upper_snake("HTTP_TRACE", LogLevel::HTTPTrace, "http_trace")]
#[case::alias_upper("WARN", LogLevel::Warning, "warning")]
#[case::lower("io_error", LogLevel::IoError, "io_error")]
fn parses_case_insensitive_non_copy_enums(
    #[case] raw: &str,
    #[case] expected: LogLevel,
    #[case] canonical: &str,
) {
    let parsed = LogLevel::from_str(raw).expect("valid log level");
    assert_eq!(parsed, expected);
    assert_eq!(
        (parsed.as_str(), parsed.to_string().as_str()),
        (canonical, canonical)
    );
}

#[rstest]
#[case::screaming_snake(EnvKey::ApiToken.as_str(), "API_TOKEN")]
#[case::screaming_snake_display(EnvKey::MaxRetries.to_string(), "MAX_RETRIES")]
#[case::camel(WireMode::FastPath.as_str(), "fastPath")]
#[case::pascal(PascalMode::DarkBlue.as_str(), "DarkBlue")]
#[case::screaming_kebab(HeaderMode::ContentLength.as_str(), "CONTENT-LENGTH")]
#[case::lowercase(LowerMode::DarkBlue.as_str(), "darkblue")]
#[case::uppercase(UpperMode::DarkBlue.as_str(), "DARKBLUE")]
#[case::copy_const(CONST_COPY, "duckduckgo")]
#[case::copy_display(CopyProvider::Exa.to_string(), "exa")]
#[case::copy_as_ref(CopyProvider::DuckDuckGo.as_ref(), "duckduckgo")]
fn supports_all_rename_all_styles_and_trait_opt_outs(
    #[case] actual: impl AsRef<str>,
    #[case] expected: &str,
) {
    assert_eq!(actual.as_ref(), expected);
    assert_eq!(WireMode::from_str("directIo"), Ok(WireMode::DirectIo));
    let by_value: fn(CopyProvider) -> &'static str = CopyProvider::as_str;
    assert_eq!(by_value(CopyProvider::Exa), "exa");
}

#[rstest]
#[case::whitespace_fast("  FAST\t", Some(TrimmedMode::Fast))]
#[case::upper_alias("F", Some(TrimmedMode::Fast))]
#[case::spaced_alias("  f  ", Some(TrimmedMode::Fast))]
#[case::tabbed_safe(" \tSafe\t ", Some(TrimmedMode::Safe))]
#[case::short_miss("sl", None)]
#[case::unknown_miss("slow", None)]
#[case::non_ascii_ws("\u{a0}fast", None)]
fn parses_const_and_trimmed_modes(#[case] raw: &str, #[case] expected: Option<TrimmedMode>) {
    assert_eq!(CONST_SENSITIVE, Some(OutputFormat::Yaml));
    assert_eq!(CONST_INSENSITIVE, Some(TrimmedMode::Fast));
    assert_eq!(CONST_MISS, None);
    assert_eq!(TrimmedMode::parse_str(raw), expected);
    assert_eq!(TrimmedMode::from_str(raw).ok(), expected);
}

#[rstest]
#[case::non_ascii_ws("\u{a0}fast")]
#[case::trimmed_unknown("  slow  ")]
fn formats_trimmed_custom_parse_errors(#[context] ctx: Context, #[case] raw: &str) {
    let err = TrimmedMode::from_str(raw).expect_err("invalid mode must fail");
    case_settings(&ctx).bind(|| assert_snapshot!(err.0));
}

#[rstest]
#[case::utf8_canonical(r#""utf-8""#, OffsetEncoding::Utf8, r#""utf-8""#)]
#[case::utf8_alias_upper_trimmed(r#""  UTF8\t""#, OffsetEncoding::Utf8, r#""utf-8""#)]
#[case::utf8_multi_alias(r#""U8""#, OffsetEncoding::Utf8, r#""utf-8""#)]
#[case::utf16_alias(r#""utf16""#, OffsetEncoding::Utf16, r#""utf-16""#)]
#[case::utf32_mixed(r#"" UtF-32 ""#, OffsetEncoding::Utf32, r#""utf-32""#)]
fn round_trips_enum_str_serde_with_trim_case_and_aliases(
    #[case] input_json: &str,
    #[case] expected: OffsetEncoding,
    #[case] canonical_json: &str,
) {
    let parsed: OffsetEncoding = serde_json::from_str(input_json).expect("valid encoding json");
    assert_eq!(parsed, expected);
    assert_eq!(
        serde_json::to_string(&parsed).expect("serializes encoding"),
        canonical_json
    );
    assert_eq!(
        OffsetEncoding::ALL_NAMES,
        &["utf-8", "utf8", "u8", "utf-16", "utf16", "utf-32", "utf32"]
    );
}

#[rstest]
fn supports_map_keys_one_way_serde_and_custom_serde_crate() {
    let map: BTreeMap<OffsetEncoding, u8> =
        serde_json::from_str(r#"{"UTF8": 1, " utf-16 ": 2}"#).expect("deserializes map keys");
    assert_eq!(
        map,
        BTreeMap::from([(OffsetEncoding::Utf8, 1), (OffsetEncoding::Utf16, 2)])
    );
    assert_eq!(
        serde_json::to_string(&map).expect("serializes map"),
        r#"{"utf-8":1,"utf-16":2}"#
    );
    assert_eq!(
        serde_json::to_string(&SerializeOnlyTarget::Macos).expect("serialize only"),
        r#""macos""#
    );
    let env: DeserializeOnlyEnv =
        serde_json::from_str(r#""Production""#).expect("deserialize only");
    assert_eq!(env, DeserializeOnlyEnv::Production);
}

#[rstest]
#[case::unknown_variant(r#""latin-1""#)]
#[case::wrong_type("42")]
fn reports_clean_serde_deserialize_errors(#[context] ctx: Context, #[case] raw_json: &str) {
    let err = serde_json::from_str::<OffsetEncoding>(raw_json)
        .expect_err("invalid json must fail")
        .to_string();
    case_settings(&ctx).bind(|| assert_snapshot!(err));
}

#[rstest]
fn rejects_uninhabited_non_copy_enum_deserialize() {
    let err = serde_json::from_str::<EmptyNonCopySerde>(r#""anything""#)
        .expect_err("uninhabited enum cannot deserialize")
        .to_string();
    assert_snapshot!(
        err,
        @"unknown variant `anything`, there are no variants at line 1 column 10"
    );
}

#[rstest]
#[expect(deprecated, reason = "exercises EnumStr on a deprecated enum")]
fn compiles_cleanly_for_deprecated_enum_str() {
    assert_eq!(
        DeprecatedEnumTarget::parse_str("alpha"),
        Some(DeprecatedEnumTarget::Alpha)
    );
    assert_eq!(
        DeprecatedEnumTarget::from_str("beta"),
        Ok(DeprecatedEnumTarget::Beta)
    );
    assert_eq!(DeprecatedEnumTarget::Alpha.as_ref(), "alpha");
    assert_eq!(
        serde_json::to_string(&DeprecatedEnumTarget::Alpha).expect("deprecated serialize"),
        r#""alpha""#
    );
    let roundtrip: DeprecatedEnumTarget =
        serde_json::from_str(r#""beta""#).expect("deprecated deserialize");
    assert_eq!(roundtrip, DeprecatedEnumTarget::Beta);
}
