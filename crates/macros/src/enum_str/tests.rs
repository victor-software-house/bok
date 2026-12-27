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
fn expands_default_kebab_case_with_rename_and_aliases() {
    let output = render_expansion(indoc! {r#"
        #[derive(EnumStr)]
        pub enum OutputFormat {
            Json,
            #[bok(alias = "yml")]
            Yaml,
            #[bok(rename = "ndjson")]
            JsonLines,
            Http2Stream,
        }
    "#});
    assert_snapshot!("enum_str_default_kebab_and_aliases", output);
}

#[test]
fn expands_case_insensitive_custom_crate_and_snake_case() {
    let output = render_expansion(indoc! {r#"
        #[derive(EnumStr)]
        #[bok(rename_all = "snake_case", case_insensitive, no_display, crate = my_bok)]
        pub(crate) enum LogLevel {
            #[bok(alias = "warn")]
            Warning,
            HTTPTrace,
        }
    "#});
    assert_snapshot!("enum_str_case_insensitive_snake_case", output);
}

#[test]
fn expands_copy_receiver_for_as_str() {
    let output = render_expansion(indoc! {r#"
        #[derive(EnumStr)]
        #[bok(rename_all = "lowercase", copy, no_from_str)]
        pub enum Provider {
            Exa,
            DuckDuckGo,
        }
    "#});
    assert_snapshot!("enum_str_copy_receiver", output);
}

#[test]
fn expands_trim_custom_err_deprecated_and_empty_enum() {
    let trimmed = render_expansion(indoc! {r#"
        #[deprecated(since = "0.0.1", note = "use NextMode")]
        #[derive(EnumStr)]
        #[bok(trim, case_insensitive, err = CustomErr, rename_all = "camelCase")]
        pub enum TrimmedMode {
            #[bok(alias = "f")]
            FastPath,
            SafePath,
        }
    "#});
    assert_snapshot!("enum_str_trim_custom_err_deprecated", trimmed);

    let empty = render_expansion("pub enum EmptySignal {}");
    assert_snapshot!("enum_str_empty", empty);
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
