use indoc::indoc;
use insta::assert_snapshot;
use rstest::{Context, rstest};

use super::expand;
use crate::{expand_derive_error, render_derive_expansion, snapshot_case_settings};

fn render_expansion(source: &str) -> String {
    render_derive_expansion(expand, source)
}

fn expand_error(source: &str) -> String {
    expand_derive_error(expand, source)
}

#[rstest]
#[case::default_kebab_and_aliases(indoc! {r#"
    #[derive(EnumStr)]
    pub enum OutputFormat {
        Json,
        #[bok(alias = "yml")]
        Yaml,
        #[bok(rename = "ndjson")]
        JsonLines,
        Http2Stream,
    }
"#})]
#[case::case_insensitive_snake_case(indoc! {r#"
    #[derive(EnumStr)]
    #[bok(rename_all = "snake_case", case_insensitive, no_display, crate = my_bok)]
    pub(crate) enum LogLevel {
        #[bok(alias = "warn")]
        Warning,
        HTTPTrace,
    }
"#})]
#[case::copy_receiver(indoc! {r#"
    #[derive(EnumStr)]
    #[bok(rename_all = "lowercase", no_copy, no_from_str)]
    pub enum Provider {
        Exa,
        DuckDuckGo,
    }
"#})]
#[case::serde_and_aliases(indoc! {r#"
    #[derive(EnumStr)]
    #[bok(trim, case_insensitive, serde)]
    pub enum OffsetEncoding {
        #[bok(rename = "utf-8", aliases("utf8", "u8"))]
        Utf8,
        #[bok(rename = "utf-16", alias = "utf16")]
        Utf16,
    }
"#})]
#[case::serialize_only_custom_serde_crate(indoc! {r#"
    #[derive(EnumStr)]
    #[bok(rename_all = "lowercase", serialize, serde_crate = ::serde_core)]
    pub enum TargetOs {
        Macos,
        Linux,
    }
"#})]
#[case::deserialize_only_no_from_str(indoc! {r#"
    #[derive(EnumStr)]
    #[bok(rename_all = "PascalCase", deserialize, no_from_str)]
    pub enum CloudEnv {
        Production,
        Development,
    }
"#})]
#[case::trim_custom_err_deprecated(indoc! {r#"
    #[deprecated(since = "0.0.1", note = "use NextMode")]
    #[derive(EnumStr)]
    #[bok(trim, case_insensitive, serde, err = CustomErr, rename_all = "camelCase")]
    pub enum TrimmedMode {
        #[bok(alias = "f")]
        FastPath,
        SafePath,
    }
"#})]
#[case::empty("pub enum EmptySignal {}")]
fn expands_enum_str_scenarios(#[context] ctx: Context, #[case] source: &str) {
    let output = render_expansion(source);
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(output));
}

#[rstest]
#[case::struct_rejected("pub struct NotAnEnum { pub a: u32 }")]
#[case::tuple_variant_rejected("pub enum Bad { Wrap(u32) }")]
#[case::struct_variant_rejected("pub enum Bad { Named { x: u32 } }")]
#[case::generic_enum_rejected("pub enum Bad<T> { A }")]
#[case::unknown_rename_all(r#"#[bok(rename_all = "train-case")] pub enum Bad { A }"#)]
#[case::duplicate_canonical_name(
    r#"pub enum Bad { #[bok(rename = "same")] First, #[bok(rename = "same")] Second }"#
)]
#[case::duplicate_case_insensitive_alias(
    r#"#[bok(case_insensitive)] pub enum Bad { #[bok(alias = "JSON")] Json }"#
)]
#[case::empty_rename(r#"pub enum Bad { #[bok(rename = "")] First }"#)]
#[case::empty_alias(r#"pub enum Bad { #[bok(alias = "")] First }"#)]
#[case::empty_aliases_list("pub enum Bad { #[bok(aliases())] First }")]
#[case::empty_string_in_aliases(r#"pub enum Bad { #[bok(aliases("ok", ""))] First }"#)]
#[case::duplicate_in_aliases(r#"pub enum Bad { #[bok(aliases("dup", "dup"))] First }"#)]
#[case::serde_conflict_no_deserialize("#[bok(serde, no_deserialize)] pub enum Bad { First }")]
#[case::serde_conflict_serialize("#[bok(serde, serialize)] pub enum Bad { First }")]
#[case::no_serde_conflict_serialize("#[bok(no_serde, serialize)] pub enum Bad { First }")]
#[case::duplicate_serde("#[bok(serde, no_serde)] pub enum Bad { First }")]
#[case::typo_rename_all_suggests(r#"#[bok(rename_all = "snake-case")] pub enum Bad { A }"#)]
#[case::unknown_enum_option("#[bok(bogus)] pub enum Bad { First }")]
#[case::typo_enum_option_suggests("#[bok(no_displayx)] pub enum Bad { First }")]
#[case::unknown_variant_option("pub enum Bad { #[bok(bogus)] First }")]
#[case::typo_variant_option_suggests(r#"pub enum Bad { #[bok(aliasx = "a")] First }"#)]
#[case::duplicate_rename_on_variant(r#"pub enum Bad { #[bok(rename = "a", rename = "b")] First }"#)]
#[case::duplicate_enum_trim("#[bok(trim, trim)] pub enum Bad { First }")]
fn rejects_invalid_inputs_with_clear_diagnostics(#[context] ctx: Context, #[case] source: &str) {
    let err = expand_error(source);
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(err));
}
