#[cfg(any(feature = "getter", feature = "builder"))]
use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use indoc::indoc;
use insta::assert_snapshot;
use proc_macro2::Span;
use rstest::{Context, rstest};

use super::CrateConfig;
#[cfg(feature = "with")]
use crate::attr::NestedDefault;
#[cfg(any(feature = "with", feature = "getter", feature = "builder"))]
use crate::attr::PrefixPolicy;
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
use crate::attr::UnknownPolicy;
#[cfg(any(feature = "with", feature = "builder"))]
use crate::attr::{BoolPolicy, ConstMode, IntoPolicy};
#[cfg(feature = "builder")]
use crate::attr::{BuilderGetterDefault, DefaultImplMode, OverwritePolicy, ToBuilderMode};
#[cfg(feature = "enum-str")]
use crate::attr::{EmitToggle, MatchMode, ReceiverMode, TrimMode};
#[cfg(feature = "getter")]
use crate::attr::{GetterReturn, MutPolicy};
#[cfg(feature = "enum-str")]
use crate::defaults::CaseRule;
use crate::snapshot_case_settings;

#[rstest]
fn parses_full_metadata_and_cascades_shared_defaults(
    #[files("tests/fixtures/full_metadata.toml")] path: PathBuf,
) {
    let manifest = fs::read_to_string(&path).expect("reads full_metadata fixture");

    let cfg = CrateConfig::parse_metadata_str(&manifest, "Cargo.toml").unwrap();
    assert!(cfg.config_file.is_none());

    #[cfg(any(feature = "getter", feature = "builder"))]
    assert_eq!(
        cfg.copy_idents,
        BTreeSet::from([String::from("Timestamp"), String::from("UserId")])
    );

    #[cfg(feature = "with")]
    {
        assert_eq!(cfg.with.prefix, PrefixPolicy::Custom(String::from("set_")));
        assert_eq!(cfg.with.into, Some(IntoPolicy::Exact));
        assert_eq!(cfg.with.bool_policy, Some(BoolPolicy::Param));
        assert_eq!(cfg.with.const_mode, Some(ConstMode::Const));
        assert_eq!(cfg.with.nested, Some(NestedDefault::Nested));
    }

    #[cfg(feature = "builder")]
    {
        assert_eq!(
            cfg.builder.setter_prefix,
            PrefixPolicy::Custom(String::from("set_"))
        );
        assert_eq!(
            cfg.builder.getter_prefix,
            PrefixPolicy::Custom(String::from("read_"))
        );
        assert_eq!(cfg.builder.into, Some(IntoPolicy::Into));
        assert_eq!(cfg.builder.bool_policy, Some(BoolPolicy::Param));
        assert_eq!(cfg.builder.const_mode, Some(ConstMode::Const));
        assert_eq!(cfg.builder.overwrite, Some(OverwritePolicy::Overwritable));
        assert_eq!(cfg.builder.getter, Some(BuilderGetterDefault::Enabled));
        assert_eq!(cfg.builder.to_builder, Some(ToBuilderMode::Omit));
        assert_eq!(cfg.builder.default_impl, Some(DefaultImplMode::Emit));
    }

    #[cfg(feature = "getter")]
    {
        assert_eq!(cfg.getter.prefix, PrefixPolicy::None);
        assert_eq!(
            cfg.getter.suffix,
            PrefixPolicy::Custom(String::from("_val"))
        );
        assert_eq!(cfg.getter.getter_return, Some(GetterReturn::Deref));
        assert_eq!(cfg.getter.mut_policy, Some(MutPolicy::WithMut));
    }

    #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
    {
        assert_eq!(cfg.defaults.const_mode, Some(ConstMode::Runtime));
        assert_eq!(cfg.defaults.default_impl, Some(DefaultImplMode::Omit));
        assert_eq!(cfg.defaults.unknown_policy, Some(UnknownPolicy::Allow));
    }

    #[cfg(feature = "enum-str")]
    assert_eq!(
        (
            cfg.enum_str.rename_all,
            cfg.enum_str.match_mode,
            cfg.enum_str.trim_mode,
            cfg.enum_str.receiver_mode,
            cfg.enum_str.display,
            cfg.enum_str.from_str,
            cfg.enum_str.serialize,
            cfg.enum_str.deserialize,
            cfg.enum_str.serde_crate.as_deref(),
        ),
        (
            Some(CaseRule::Snake),
            Some(MatchMode::Insensitive),
            Some(TrimMode::Trim),
            Some(ReceiverMode::Ref),
            Some(EmitToggle::Skip),
            Some(EmitToggle::Skip),
            Some(EmitToggle::Emit),
            Some(EmitToggle::Skip),
            Some("::custom_serde"),
        )
    );
}

#[rstest]
fn inline_metadata_overrides_external_bok_toml() {
    let external = indoc! {r#"
        into = "into"

        [with]
        prefix = "from_file_"
    "#};
    let manifest = indoc! {r#"
        [package]
        name = "demo"
        version = "0.1.0"

        [package.metadata.bok]
        config = "bok.toml"
        into = "exact"
    "#};

    let cfg = CrateConfig::parse_with_external_str(manifest, "bok.toml", external).unwrap();
    assert_eq!(cfg.config_file.as_deref(), Some("bok.toml"));
    #[cfg(feature = "with")]
    {
        assert_eq!(
            cfg.with.prefix,
            PrefixPolicy::Custom(String::from("from_file_"))
        );
        assert_eq!(cfg.with.into, Some(IntoPolicy::Exact));
    }
    assert!(!cfg.dep_track().is_empty());
}

#[rstest]
fn external_section_overrides_manifest_root_shared_keys() {
    let external = indoc! {r#"
        into = "into"

        [with]
        into = "exact"

        [defaults]
        const = false
    "#};
    let manifest = indoc! {r#"
        [package]
        name = "demo"
        version = "0.1.0"

        [package.metadata.bok]
        config = "bok.toml"
        const = true
    "#};

    let cfg = CrateConfig::parse_with_external_str(manifest, "bok.toml", external).unwrap();
    #[cfg(feature = "with")]
    {
        assert_eq!(cfg.with.into, Some(IntoPolicy::Exact));
        assert_eq!(cfg.with.const_mode, Some(ConstMode::Const));
    }
    #[cfg(feature = "builder")]
    {
        assert_eq!(cfg.builder.into, Some(IntoPolicy::Into));
        assert_eq!(cfg.builder.const_mode, Some(ConstMode::Const));
    }
    #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
    {
        assert_eq!(cfg.defaults.const_mode, Some(ConstMode::Runtime));

        let manifest_with_section = indoc! {r#"
            [package]
            name = "demo"
            version = "0.1.0"

            [package.metadata.bok]
            config = "bok.toml"
            const = true

            [package.metadata.bok.defaults]
            const = true
        "#};
        let overridden =
            CrateConfig::parse_with_external_str(manifest_with_section, "bok.toml", external)
                .unwrap();
        assert_eq!(overridden.defaults.const_mode, Some(ConstMode::Const));
    }
}

#[rstest]
#[case::unknown_root_key(indoc! {r#"
    [package.metadata.bok]
    intoo = "into"
"#})]
#[case::ambiguous_builder_prefix(indoc! {r#"
    [package.metadata.bok.builder]
    prefix = "set_"
"#})]
#[case::empty_prefix_rejected(indoc! {r#"
    [package.metadata.bok.with]
    prefix = ""
"#})]
#[case::conflicting_prefix_and_no_prefix(indoc! {r#"
    [package.metadata.bok.with]
    prefix = "set_"
    no_prefix = true
"#})]
#[case::invalid_into_value(indoc! {r#"
    [package.metadata.bok]
    into = "always"
"#})]
#[case::invalid_bool_value(indoc! {r#"
    [package.metadata.bok]
    bool = "always"
"#})]
#[case::invalid_return_value(indoc! {r#"
    [package.metadata.bok.getter]
    return = "owned"
"#})]
#[case::invalid_crate_path(indoc! {r#"
    [package.metadata.bok]
    crate = "123 bad"
"#})]
#[case::conflicting_suffix_and_no_suffix(indoc! {r#"
    [package.metadata.bok.getter]
    suffix = "_val"
    no_suffix = true
"#})]
#[case::unknown_with_key(indoc! {"
    [package.metadata.bok.with]
    bogus = true
"})]
#[case::unknown_getter_key(indoc! {"
    [package.metadata.bok.getter]
    bogus = true
"})]
#[case::unknown_defaults_key(indoc! {"
    [package.metadata.bok.defaults]
    bogus = true
"})]
#[case::unknown_enum_str_key(indoc! {"
    [package.metadata.bok.enum_str]
    bogus = true
"})]
#[case::invalid_rename_all_typo(indoc! {r#"
    [package.metadata.bok.enum_str]
    rename_all = "kebab_case"
"#})]
#[case::overlapping_enum_str_serde_and_serialize(indoc! {"
    [package.metadata.bok.enum_str]
    serde = true
    serialize = false
"})]
#[case::invalid_serde_crate_path(indoc! {r#"
    [package.metadata.bok.enum_str]
    serde_crate = "123 bad"
"#})]
#[case::nested_external_config_rejected(indoc! {r#"
    config = "other.toml"
"#})]
#[case::absolute_config_path_rejected(indoc! {r#"
    [package.metadata.bok]
    config = "/etc/bok.toml"
"#})]
#[case::parent_dir_config_path_rejected(indoc! {r#"
    [package.metadata.bok]
    config = "../bok.toml"
"#})]
#[case::backslash_config_path_rejected(indoc! {r#"
    [package.metadata.bok]
    config = "cfg\\bok.toml"
"#})]
#[case::curdir_only_config_path_rejected(indoc! {r#"
    [package.metadata.bok]
    config = "."
"#})]
fn rejects_invalid_crate_config(#[context] ctx: Context, #[case] raw: &str) {
    let err = if ctx.description == Some("nested_external_config_rejected") {
        let minimal_manifest = indoc! {r#"
            [package]
            name = "demo"
        "#};
        CrateConfig::parse_with_external_str(minimal_manifest, "bok.toml", raw)
            .err()
            .expect("expected config error")
    } else {
        CrateConfig::parse_metadata_str(raw, "Cargo.toml")
            .err()
            .expect("expected config error")
    };
    snapshot_case_settings(&ctx).bind(|| {
        assert_snapshot!(err.to_string());
    });
}

#[cfg(all(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "enum-str"
))]
#[rstest]
#[case::with("with")]
#[case::getter("getter")]
#[case::builder("builder")]
#[case::fn_builder("fn_builder")]
#[case::enum_str("enum_str")]
fn crate_config_flows_end_to_end_into_every_derive_and_fn_builder(
    #[context] ctx: Context,
    #[files("tests/fixtures/end_to_end_metadata.toml")] path: PathBuf,
    #[case] derive_name: &str,
) {
    use proc_macro2::TokenStream;
    use syn::{DeriveInput, parse_str};

    use crate::{builder, enum_str, getter, pretty_tokens, with};

    let manifest = fs::read_to_string(&path).expect("reads end_to_end_metadata fixture");
    let cfg = CrateConfig::parse_metadata_str(&manifest, "Cargo.toml").expect("valid config");

    let struct_input: DeriveInput = parse_str(indoc! {"
        pub struct Account {
            pub id: UserId,
            pub name: String,
        }
    "})
    .expect("valid struct");

    let rendered = match derive_name {
        "with" => {
            pretty_tokens(with::expand_with_config(&struct_input, &cfg).expect("With expands"))
        }
        "getter" => {
            pretty_tokens(getter::expand_with_config(&struct_input, &cfg).expect("Getter expands"))
        }
        "builder" => pretty_tokens(
            builder::expand_derive_with_config(&struct_input, &cfg).expect("Builder expands"),
        ),
        "fn_builder" => {
            let fn_attr: TokenStream = "".parse().expect("empty attr");
            let fn_item: TokenStream =
                "pub fn fetch(id: UserId, host: String) -> usize { let _ = (id, host); 0 }"
                    .parse()
                    .expect("valid fn");
            pretty_tokens(
                builder::expand_attr_with_config(fn_attr, fn_item, &cfg)
                    .expect("fn builder expands"),
            )
        }
        "enum_str" => {
            let enum_input: DeriveInput =
                parse_str("pub enum AuditEvent { UserCreated, OrderPaid }").expect("valid enum");
            pretty_tokens(enum_str::expand_with_config(&enum_input, &cfg).expect("EnumStr expands"))
        }
        other => panic!("unexpected derive {other}"),
    };

    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(rendered));
}

#[rstest]
fn loads_and_caches_valid_disk_config(
    #[files("tests/fixtures/disk_config/valid/Cargo.toml")] manifest_path: PathBuf,
) {
    let dir = manifest_path.parent().expect("fixture dir");
    let span = Span::call_site();

    let empty_dir = dir.parent().expect("disk_config parent has no Cargo.toml");
    let missing =
        CrateConfig::for_manifest_dir(empty_dir, span).expect("missing Cargo.toml defaults");
    assert!(missing.config_file.is_none());

    let first = CrateConfig::for_manifest_dir(dir, span).expect("loads valid disk fixture");
    let cached = CrateConfig::for_manifest_dir(dir, span).expect("hits cache");
    #[cfg(feature = "with")]
    {
        assert_eq!(
            first.with.prefix,
            PrefixPolicy::Custom(String::from("first_"))
        );
        assert_eq!(cached.with.prefix, first.with.prefix);
    }
}

#[rstest]
fn reports_missing_external_disk_config(
    #[files("tests/fixtures/disk_config/missing_external/Cargo.toml")] manifest_path: PathBuf,
) {
    let dir = manifest_path.parent().expect("fixture dir");
    let missing_ext = CrateConfig::for_manifest_dir(dir, Span::call_site())
        .err()
        .expect("missing bok.toml errors");
    assert_snapshot!(
        missing_ext.to_string(),
        @"cannot read `[package.metadata.bok]` config file `bok.toml`: No such file or directory (os error 2)"
    );
}

#[rstest]
fn cascades_workspace_metadata_into_members_and_skips_excluded(
    #[files("tests/fixtures/disk_config/workspace/crates/member/Cargo.toml")] member_path: PathBuf,
    #[files("tests/fixtures/disk_config/workspace/excluded/Cargo.toml")] excluded_path: PathBuf,
) {
    let span = Span::call_site();
    let member = CrateConfig::for_manifest_dir(member_path.parent().expect("member dir"), span)
        .expect("loads member config");
    assert_eq!(member.dep_files, vec!["../../Cargo.toml", "../../bok.toml"]);
    assert!(!member.dep_track().is_empty());
    #[cfg(any(feature = "getter", feature = "builder"))]
    assert_eq!(
        member.copy_idents,
        BTreeSet::from([String::from("WorkspaceId"), String::from("MemberId")])
    );
    #[cfg(feature = "enum-str")]
    assert_eq!(
        (
            member.enum_str.rename_all,
            member.enum_str.trim_mode,
            member.enum_str.serialize,
            member.enum_str.deserialize,
            member.enum_str.serde_crate.as_deref(),
        ),
        (
            Some(CaseRule::Snake),
            Some(TrimMode::Trim),
            Some(EmitToggle::Emit),
            Some(EmitToggle::Skip),
            Some("::serde_core"),
        )
    );
    let excluded =
        CrateConfig::for_manifest_dir(excluded_path.parent().expect("excluded dir"), span)
            .expect("loads excluded config");
    assert_eq!(excluded.dep_files, Vec::<String>::new());
    #[cfg(feature = "enum-str")]
    assert_eq!(
        (excluded.enum_str.rename_all, excluded.enum_str.serialize),
        (None, None)
    );
}

#[rstest]
fn layered_workspace_and_crate_scopes_preserve_precedence() {
    let ws = indoc! {r#"
        [workspace]
        members = ["crates/*"]
        [workspace.metadata.bok]
        into = "into"
        const = true
        [workspace.metadata.bok.enum_str]
        rename_all = "lowercase"
        serde = true
    "#};
    let member = indoc! {r#"
        [package]
        name = "demo"
        [package.metadata.bok]
        const = false
        [package.metadata.bok.enum_str]
        deserialize = false
    "#};
    let cfg = CrateConfig::parse_layered_str(Some(("../../Cargo.toml", ws)), None, member, None)
        .expect("layered config");
    #[cfg(feature = "with")]
    assert_eq!(
        (cfg.with.into, cfg.with.const_mode),
        (Some(IntoPolicy::Into), Some(ConstMode::Runtime))
    );
    #[cfg(feature = "enum-str")]
    assert_eq!(
        (
            cfg.enum_str.rename_all,
            cfg.enum_str.serialize,
            cfg.enum_str.deserialize
        ),
        (
            Some(CaseRule::Lower),
            Some(EmitToggle::Emit),
            Some(EmitToggle::Skip)
        )
    );
}

#[rstest]
fn reports_invalid_external_bok_toml_on_disk(
    #[files("tests/fixtures/disk_config/invalid_external/Cargo.toml")] manifest_path: PathBuf,
) {
    let dir = manifest_path.parent().expect("fixture dir");
    let broken = CrateConfig::for_manifest_dir(dir, Span::call_site())
        .err()
        .expect("invalid bok.toml errors");
    assert_snapshot!(
        broken.to_string(),
        @"
    invalid `bok.toml`: failed to parse TOML: TOML parse error at line 1, column 6
      |
    1 | [with
      |      ^
    unclosed table, expected `]`
    "
    );
}
