//! Tests Cargo workspace lookup and member rules.

use std::path::PathBuf;

use indoc::indoc;
use proc_macro2::Span;
use rstest::rstest;
use toml_edit::Document;

use super::WorkspaceMembership;
#[cfg(feature = "enum-str")]
use crate::defaults::CaseRule;
use crate::syntax::config::{CrateConfig, load_from_manifest_dir};

#[rstest]
#[case::literal_member_overrides_exclude(
    indoc! {r#"
        [workspace]
        members = ["tools/cli"]
        exclude = ["tools"]
    "#},
    "tools/cli",
    true
)]
#[case::excluded_sibling_under_exclude(
    indoc! {r#"
        [workspace]
        members = ["tools/cli"]
        exclude = ["tools"]
    "#},
    "tools/other",
    false
)]
#[case::glob_member_respects_exclude(
    indoc! {r#"
        [workspace]
        members = ["tools/*"]
        exclude = ["tools/excluded"]
    "#},
    "tools/excluded",
    false
)]
#[case::glob_member_allows_non_excluded(
    indoc! {r#"
        [workspace]
        members = ["tools/*"]
        exclude = ["tools/excluded"]
    "#},
    "tools/ok",
    true
)]
#[case::absent_members_does_not_claim_descendants(
    indoc! {r#"
        [workspace]
        exclude = ["blocked"]
    "#},
    "vendor/stray",
    false
)]
fn membership_matches_cargo_rules(
    #[case] manifest: &str,
    #[case] rel_path: &str,
    #[case] expected: bool,
) {
    let doc = Document::parse(manifest.to_owned()).expect("valid toml");
    let membership = WorkspaceMembership::from_manifest(doc.as_table()).expect("has workspace");
    assert_eq!(membership.contains(rel_path), expected);
}

#[rstest]
fn resolves_path_dep_and_package_workspace_and_ignores_stray_vendor(
    #[files("tests/fixtures/disk_config/workspace_edges/path_dep/Cargo.toml")] path_dep: PathBuf,
    #[files("tests/fixtures/disk_config/workspace_edges/inherited_dep/Cargo.toml")]
    inherited_dep: PathBuf,
    #[files("tests/fixtures/disk_config/workspace_edges/vendor/stray/Cargo.toml")] stray: PathBuf,
    #[files("tests/fixtures/disk_config/linked_sibling/Cargo.toml")] linked: PathBuf,
) {
    let span = Span::call_site();

    let dep_cfg = CrateConfig::for_manifest_dir(path_dep.parent().expect("path_dep dir"), span)
        .expect("loads path dep config");
    assert_eq!(dep_cfg.dep_files, vec!["../Cargo.toml"]);
    #[cfg(feature = "enum-str")]
    assert_eq!(dep_cfg.enum_str.rename_all, Some(CaseRule::Kebab));

    let inherited_cfg =
        CrateConfig::for_manifest_dir(inherited_dep.parent().expect("inherited_dep dir"), span)
            .expect("loads inherited workspace dep config");
    assert_eq!(inherited_cfg.dep_files, vec!["../Cargo.toml"]);
    #[cfg(feature = "enum-str")]
    assert_eq!(inherited_cfg.enum_str.rename_all, Some(CaseRule::Kebab));

    let stray_cfg = CrateConfig::for_manifest_dir(stray.parent().expect("stray dir"), span)
        .expect("loads stray vendor config");
    assert_eq!(stray_cfg.dep_files, Vec::<String>::new());
    #[cfg(feature = "enum-str")]
    assert_eq!(stray_cfg.enum_str.rename_all, None);

    let linked_cfg = CrateConfig::for_manifest_dir(linked.parent().expect("linked dir"), span)
        .expect("loads package.workspace linked config");
    assert_eq!(linked_cfg.dep_files, vec!["../workspace_edges/Cargo.toml"]);
    #[cfg(feature = "enum-str")]
    assert_eq!(linked_cfg.enum_str.rename_all, Some(CaseRule::Kebab));
}

#[rstest]
fn stamps_absent_ancestor_manifests_for_cache_invalidation(
    #[files("tests/fixtures/disk_config/workspace_edges/vendor/stray/Cargo.toml")] stray: PathBuf,
) {
    let stray_dir = stray.parent().expect("stray dir");
    let (_, stamps) = load_from_manifest_dir(stray_dir);
    let absent_vendor_manifest = stray_dir.parent().expect("vendor dir").join("Cargo.toml");
    assert!(
        stamps
            .iter()
            .any(|(path, stamp)| path == &absent_vendor_manifest && stamp.is_none()),
        "expected absent ancestor Cargo.toml to carry a None stamp: {stamps:?}"
    );
}
