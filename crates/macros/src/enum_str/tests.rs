use indoc::indoc;
use insta::assert_snapshot;
use proc_macro2::TokenStream;
use rstest::rstest;
use syn::File;

use super::expand;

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

#[rstest]
#[case::struct_rejected(
    "pub struct NotAnEnum { pub a: u32 }",
    "`#[derive(EnumStr)]` only supports enums with unit variants"
)]
#[case::tuple_variant_rejected(
    "pub enum Bad { Wrap(u32) }",
    "`#[derive(EnumStr)]` only supports unit variants without fields"
)]
#[case::struct_variant_rejected(
    "pub enum Bad { Named { x: u32 } }",
    "`#[derive(EnumStr)]` only supports unit variants without fields"
)]
#[case::generic_enum_rejected(
    "pub enum Bad<T> { A }",
    "`#[derive(EnumStr)]` does not support generic enums"
)]
#[case::unknown_rename_all(
    r#"#[bok(rename_all = "train-case")] pub enum Bad { A }"#,
    "unknown `rename_all` case `train-case`; expected one of: kebab-case, snake_case, SCREAMING_SNAKE_CASE, SCREAMING-KEBAB-CASE, camelCase, PascalCase, lowercase, UPPERCASE"
)]
#[case::duplicate_canonical_name(
    r#"pub enum Bad { #[bok(rename = "same")] First, #[bok(rename = "same")] Second }"#,
    "duplicate enum string `same` (conflicts with `same`)"
)]
#[case::duplicate_case_insensitive_alias(
    r#"#[bok(case_insensitive)] pub enum Bad { #[bok(alias = "JSON")] Json }"#,
    "duplicate enum string `JSON` (conflicts with `json`)"
)]
#[case::empty_rename(
    r#"pub enum Bad { #[bok(rename = "")] First }"#,
    "`rename` must not be empty"
)]
#[case::empty_alias(
    r#"pub enum Bad { #[bok(alias = "")] First }"#,
    "`alias` must not be empty"
)]
#[case::typo_rename_all_suggests(
    r#"#[bok(rename_all = "snake-case")] pub enum Bad { A }"#,
    "unknown `rename_all` case `snake-case`; did you mean `snake_case`?; expected one of: kebab-case, snake_case, SCREAMING_SNAKE_CASE, SCREAMING-KEBAB-CASE, camelCase, PascalCase, lowercase, UPPERCASE"
)]
#[case::unknown_enum_option(
    "#[bok(bogus)] pub enum Bad { First }",
    "unknown `#[bok(bogus)]` option on enum"
)]
#[case::typo_enum_option_suggests(
    "#[bok(no_displayx)] pub enum Bad { First }",
    "unknown `#[bok(no_displayx)]` option on enum; did you mean `no_display`?"
)]
#[case::unknown_variant_option(
    "pub enum Bad { #[bok(bogus)] First }",
    "unknown `#[bok(bogus)]` option on variant"
)]
#[case::typo_variant_option_suggests(
    r#"pub enum Bad { #[bok(aliasx = "a")] First }"#,
    "unknown `#[bok(aliasx)]` option on variant; did you mean `alias`?"
)]
fn rejects_invalid_inputs_with_clear_diagnostics(#[case] source: &str, #[case] expected: &str) {
    assert_eq!(expand_error(source), expected);
}
