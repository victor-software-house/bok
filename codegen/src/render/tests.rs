//! Tests for `bok-codegen` emitters and error messages.

use std::collections::BTreeMap;
use std::path::PathBuf;

use indoc::indoc;
use insta::internals::SettingsBindDropGuard;
use insta::{Settings, assert_snapshot};
use quote::quote;
use rstest::{Context, fixture, rstest};

use super::{format_tokens, render_config, render_defaults, render_grammars};
use crate::error::CodegenError;
use crate::schema::config::ConfigSchema;
use crate::schema::defaults::DefaultsSchema;
use crate::schema::grammar::GrammarSchema;
use crate::schema::load_toml;

#[fixture]
fn codegen_snapshots() -> SettingsBindDropGuard {
    let mut settings = Settings::clone_current();
    settings.set_prepend_module_to_snapshot(false);
    settings.set_omit_expression(true);
    settings.bind_to_scope()
}

fn case_settings(ctx: &Context) -> Settings {
    let mut settings = Settings::clone_current();
    if let Some(desc) = ctx.description {
        settings.set_snapshot_suffix(desc);
    }
    settings
}

#[fixture]
fn sample_cfgs() -> BTreeMap<String, String> {
    BTreeMap::from([
        (
            String::from("any_derive"),
            String::from(r#"feature = "with""#),
        ),
        (String::from("with"), String::from(r#"feature = "with""#)),
        (
            String::from("builder"),
            String::from(r#"feature = "builder""#),
        ),
    ])
}

#[rstest]
fn renders_synthetic_defaults_module(
    _codegen_snapshots: SettingsBindDropGuard,
    #[files("tests/fixtures/synthetic_defaults.toml")] path: PathBuf,
) {
    let schema: DefaultsSchema = load_toml(&path).expect("valid synthetic defaults fixture");
    schema.validate().expect("synthetic defaults validate");
    let tokens = render_defaults(&schema).expect("defaults tokens emit");
    let formatted = format_tokens("defaults/generated.rs", tokens).expect("formats cleanly");
    assert_snapshot!("synthetic_defaults_module", formatted);
}

#[rstest]
fn renders_synthetic_config_module(
    _codegen_snapshots: SettingsBindDropGuard,
    sample_cfgs: BTreeMap<String, String>,
    #[files("tests/fixtures/synthetic_config.toml")] path: PathBuf,
) {
    let schema: ConfigSchema = load_toml(&path).expect("valid synthetic config fixture");
    let tokens = render_config(&schema, &sample_cfgs).expect("config tokens emit");
    let formatted = format_tokens("config/generated.rs", tokens).expect("formats cleanly");
    assert_snapshot!("synthetic_config_module", formatted);
}

#[rstest]
#[case::atoms("crates/macros/src/syntax/attr/generated/atoms.rs")]
#[case::struct_grammar("crates/macros/src/syntax/attr/generated/struct_grammar.rs")]
fn renders_synthetic_grammar_modules(
    _codegen_snapshots: SettingsBindDropGuard,
    #[context] ctx: Context,
    #[files("tests/fixtures/synthetic_grammar.toml")] path: PathBuf,
    #[case] rel_path: &str,
) {
    let schema: GrammarSchema = load_toml(&path).expect("valid synthetic grammar fixture");
    let mut rendered = render_grammars(&schema).expect("grammar tokens emit");
    let tokens = rendered.remove(rel_path).expect("requested module emitted");
    let formatted = format_tokens(rel_path, tokens).expect("formats cleanly");
    case_settings(&ctx).bind(|| assert_snapshot!(formatted));
}

#[rstest]
#[case::unknown_cfg_on_atom(
    indoc! {r#"
        grammars = []

        [cfgs]
        with = 'feature = "with"'

        [[atoms]]
        name = "BadAtom"
        doc = "Missing cfg alias."
        cfg = "missing"
        shape = "wrapper"
        inner_ty = "BoolPolicy"
        [[atoms.variants]]
        keyword = "flag"
        expr = "BoolPolicy::Flag"
    "#}
)]
#[case::unknown_atom_in_grammar(
    indoc! {r#"
        atoms = []

        [cfgs]
        with = 'feature = "with"'

        [[grammars]]
        name = "BadAttr"
        doc = "Missing atom."
        module = "enum_grammar"
        cfg = "with"
        target = "bad"
        [[grammars.atoms]]
        variant = "Missing"
        atom = "NoSuchAtom"
    "#}
)]
#[case::duplicate_atom_keyword(
    indoc! {r#"
        grammars = []

        [cfgs]
        with = 'feature = "with"'

        [[atoms]]
        name = "DupAtom"
        doc = "Duplicate keyword."
        cfg = "with"
        shape = "wrapper"
        inner_ty = "BoolPolicy"
        [[atoms.variants]]
        keyword = "flag"
        expr = "BoolPolicy::Flag"
        [[atoms.variants]]
        keyword = "flag"
        expr = "BoolPolicy::Param"
    "#}
)]
#[case::missing_wrapper_inner_ty(
    indoc! {r#"
        grammars = []

        [cfgs]
        with = 'feature = "with"'

        [[atoms]]
        name = "MissingInner"
        doc = "Missing inner_ty."
        cfg = "with"
        shape = "wrapper"
        [[atoms.variants]]
        keyword = "flag"
        expr = "BoolPolicy::Flag"
    "#}
)]
#[case::invalid_type_snippet(
    indoc! {r#"
        grammars = []

        [cfgs]
        with = 'feature = "with"'

        [[atoms]]
        name = "BadTy"
        doc = "Invalid Rust type."
        cfg = "with"
        shape = "wrapper"
        inner_ty = "fn( ->"
        [[atoms.variants]]
        keyword = "flag"
        expr = "BoolPolicy::Flag"
    "#}
)]
#[case::invalid_cfg_snippet(
    indoc! {r#"
        grammars = []

        [cfgs]
        with = 'feature === "with"'

        [[atoms]]
        name = "BadCfg"
        doc = "Invalid cfg predicate."
        cfg = "with"
        shape = "wrapper"
        inner_ty = "BoolPolicy"
        [[atoms.variants]]
        keyword = "flag"
        expr = "BoolPolicy::Flag"
    "#}
)]
fn reports_grammar_codegen_errors(
    _codegen_snapshots: SettingsBindDropGuard,
    #[context] ctx: Context,
    #[case] raw_toml: &str,
) {
    let schema: GrammarSchema = toml::from_str(raw_toml).expect("valid TOML structure");
    let err = render_grammars(&schema).expect_err("invalid grammar schema must fail");
    case_settings(&ctx).bind(|| assert_snapshot!(err.to_string()));
}

#[rstest]
#[case::unknown_section_cfg(
    indoc! {r#"
        enums = []
        [root]
        keys = ["config"]
        [[sections]]
        name = "ghost"
        cfg = "nonexistent"
        fields = []
    "#}
)]
#[case::unknown_enum_ref(
    indoc! {r#"
        enums = []
        [root]
        keys = ["config"]
        [[sections]]
        name = "with"
        cfg = "with"
        [[sections.fields]]
        key = "into"
        parser = "enum_str"
        enum_ref = "missing_enum"
        field = "into"
    "#}
)]
#[case::missing_toggle_off(
    indoc! {r#"
        enums = []
        [root]
        keys = ["config"]
        [[sections]]
        name = "with"
        cfg = "with"
        [[sections.fields]]
        key = "const"
        parser = "toggle"
        on = "ConstMode::Const"
        field = "const_mode"
    "#}
)]
#[case::duplicate_root_key(
    indoc! {r#"
        enums = []
        sections = []
        [root]
        keys = ["into", "into"]
    "#}
)]
fn reports_config_codegen_errors(
    _codegen_snapshots: SettingsBindDropGuard,
    #[context] ctx: Context,
    sample_cfgs: BTreeMap<String, String>,
    #[case] raw_toml: &str,
) {
    let schema: ConfigSchema = toml::from_str(raw_toml).expect("valid TOML structure");
    let err = render_config(&schema, &sample_cfgs).expect_err("invalid config schema must fail");
    case_settings(&ctx).bind(|| assert_snapshot!(err.to_string()));
}

#[rstest]
fn reports_invalid_generated_token_stream() {
    let err = format_tokens("broken.rs", quote! { fn () }).expect_err("invalid tokens must fail");
    assert!(matches!(
        err,
        CodegenError::ParseGenerated { path: _, source: _ }
    ));
    assert_snapshot!(
        err.to_string(),
        @"parse generated Rust `broken.rs`: expected identifier"
    );
}
