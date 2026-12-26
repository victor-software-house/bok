use core::str::FromStr;

use bok::{CaseSensitivity, EnumStr, ParseEnumError, UserEnumFormatter};
use insta::assert_snapshot;
use rstest::rstest;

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
#[bok(rename_all = "snake_case", case_insensitive)]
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
#[bok(rename_all = "lowercase", copy)]
enum CopyProvider {
    Exa,
    DuckDuckGo,
}

const CONST_JSON: &str = OutputFormat::Json.as_str();
const CONST_COPY: &str = CopyProvider::DuckDuckGo.as_str();

#[test]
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
    assert_eq!(OutputFormat::Http2Stream.to_string(), "http2-stream");
    assert_eq!(OutputFormat::JsonLines.as_ref(), "ndjson");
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

#[test]
fn formats_parse_error_and_handles_case_insensitive_non_copy_enums() {
    let err = OutputFormat::from_str("toml").expect_err("unknown format must fail");
    assert_snapshot!(
        err.to_string(),
        @r#"invalid OutputFormat "toml"; expected one of: json, yaml, ndjson, http2-stream"#
    );
    assert_eq!(err.suggestion(), None);

    let typo = OutputFormat::from_str("jsno").expect_err("typo must fail");
    assert_eq!(typo.suggestion(), Some("json"));
    assert_snapshot!(
        typo.to_string(),
        @r#"invalid OutputFormat "jsno"; did you mean `json`?; expected one of: json, yaml, ndjson, http2-stream"#
    );
    assert_snapshot!(
        typo.display_with(&UserEnumFormatter).to_string(),
        @r#"unknown value "jsno"; did you mean "json"?; expected one of: json, yaml, ndjson, http2-stream"#
    );

    assert_eq!(LogLevel::from_str("HTTP_TRACE"), Ok(LogLevel::HTTPTrace));
    assert_eq!(LogLevel::from_str("WARN"), Ok(LogLevel::Warning));
    assert_eq!(LogLevel::from_str("io_error"), Ok(LogLevel::IoError));
    assert_eq!(LogLevel::HTTPTrace.as_str(), "http_trace");
    assert_eq!(LogLevel::Warning.to_string(), "warning");
}

#[test]
fn supports_all_rename_all_styles_and_trait_opt_outs() {
    assert_eq!(EnvKey::ApiToken.as_str(), "API_TOKEN");
    assert_eq!(EnvKey::MaxRetries.to_string(), "MAX_RETRIES");
    assert_eq!(WireMode::FastPath.as_str(), "fastPath");
    assert_eq!(WireMode::from_str("directIo"), Ok(WireMode::DirectIo));
    assert_eq!(PascalMode::DarkBlue.as_str(), "DarkBlue");
    assert_eq!(HeaderMode::ContentLength.as_str(), "CONTENT-LENGTH");
    assert_eq!(LowerMode::DarkBlue.as_str(), "darkblue");
    assert_eq!(UpperMode::DarkBlue.as_str(), "DARKBLUE");
    assert_eq!(CONST_COPY, "duckduckgo");
    let by_value: fn(CopyProvider) -> &'static str = CopyProvider::as_str;
    assert_eq!(by_value(CopyProvider::Exa), "exa");
    assert_eq!(by_value(CopyProvider::DuckDuckGo), "duckduckgo");
    assert_eq!(CopyProvider::Exa.to_string(), "exa");
    assert_eq!(CopyProvider::DuckDuckGo.as_ref(), "duckduckgo");
}
