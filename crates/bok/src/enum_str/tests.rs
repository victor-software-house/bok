#[cfg(feature = "alloc")]
extern crate alloc;

use core::fmt;

use rstest::rstest;

use super::{
    CaseSensitivity, DefaultEnumFormatter, ParseEnumError, ParseEnumFormatter, ParseEnumReason,
    UserEnumFormatter,
};

struct CatalogFormatter<'a> {
    unknown_label: &'a str,
    hint_prefix: &'a str,
}

impl ParseEnumFormatter for CatalogFormatter<'_> {
    fn fmt_error(&self, error: &ParseEnumError, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.unknown_label)?;
        if let Some(input) = error.sanitized_input() {
            write!(f, " {input}")?;
        }
        if let Some(suggestion) = error.suggestion() {
            write!(f, "; {} `{suggestion}`?", self.hint_prefix)?;
        }
        Ok(())
    }
}

const fn assert_send_sync_copy<T: Send + Sync + Copy + Unpin>() {}

#[rstest]
fn captures_structured_metadata_truncation_and_custom_formatters() {
    assert_send_sync_copy::<ParseEnumError>();
    assert_send_sync_copy::<ParseEnumReason>();
    assert_send_sync_copy::<CaseSensitivity>();
    assert_send_sync_copy::<DefaultEnumFormatter>();
    assert_send_sync_copy::<UserEnumFormatter>();

    let err = ParseEnumError::for_input(
        "Format",
        "jsno",
        &["json", "yaml"],
        CaseSensitivity::Sensitive,
    );
    assert_eq!(err.reason(), ParseEnumReason::UnknownVariant);
    assert_eq!(err.code(), "bok.enum_str.unknown_variant");
    assert_eq!(err.enum_name(), "Format");
    assert_eq!(err.input(), Some("jsno"));
    assert!(!err.input_truncated());
    assert_eq!(err.expected(), &["json", "yaml"]);
    assert_eq!(err.case_sensitivity(), CaseSensitivity::Sensitive);
    assert_eq!(err.suggestion(), Some("json"));

    let empty =
        ParseEnumError::for_input("Format", "", &["json", "yaml"], CaseSensitivity::Sensitive);
    assert_eq!(empty.reason(), ParseEnumReason::EmptyInput);
    assert_eq!(empty.code(), "bok.enum_str.empty_input");

    let bare = ParseEnumError::new("Never", &[]);
    assert_eq!(bare.input(), None);
    assert_eq!(bare.suggestion(), None);

    let long = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let clipped =
        ParseEnumError::for_input("Format", long, &["json"], CaseSensitivity::Insensitive);
    assert!(clipped.input_truncated());
    assert_eq!(clipped.input().map(str::len), Some(48));
    assert_eq!(clipped.suggestion(), None);

    #[cfg(feature = "alloc")]
    {
        let catalog = CatalogFormatter {
            unknown_label: "unrecognized option",
            hint_prefix: "try",
        };
        assert_eq!(
            alloc::format!("{}", err.display_with(&DefaultEnumFormatter)),
            r#"invalid Format "jsno"; did you mean `json`?; expected one of: json, yaml"#
        );
        assert_eq!(
            alloc::format!("{}", err.display_with(&UserEnumFormatter)),
            r#"unknown value "jsno"; did you mean "json"?; expected one of: json, yaml"#
        );
        assert_eq!(
            alloc::format!("{}", err.display_with(&catalog)),
            r#"unrecognized option "jsno"; try `json`?"#
        );
        assert_eq!(alloc::format!("{bare}"), "invalid Never");
    }
}

#[cfg(feature = "alloc")]
#[rstest]
#[case::typo(
    "jsno",
    r#"invalid Format "jsno"; did you mean `json`?; expected one of: json, yaml"#
)]
#[case::ansi_control(
    "\x1b[31mboom\n",
    r#"invalid Format "\u{1b}[31mboom\n"; expected one of: json, yaml"#
)]
#[case::bidi_format_tag_and_cgj(
    "a\u{202E}\u{200B}\u{2066}b\u{FEFF}\u{2028}\u{2029}\u{034F}\u{E0041}'c",
    r#"invalid Format "a\u{202e}\u{200b}\u{2066}b\u{feff}\u{2028}\u{2029}\u{34f}\u{e0041}'c"; expected one of: json, yaml"#
)]
#[case::truncated_long(
    "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    r#"invalid Format "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa..."; expected one of: json, yaml"#
)]
fn formats_sanitized_parse_enum_errors(#[case] input: &str, #[case] expected: &str) {
    let err = ParseEnumError::for_input(
        "Format",
        input,
        &["json", "yaml"],
        CaseSensitivity::Sensitive,
    );
    assert_eq!(alloc::format!("{err}"), expected);
}
