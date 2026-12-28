use rstest::rstest;

use super::*;

#[rstest]
#[case::kebab("kebab-case", Some(CaseRule::Kebab))]
#[case::upper("UPPERCASE", Some(CaseRule::Upper))]
#[case::unknown("unknown", None)]
fn resolves_case_rule_by_name(#[case] raw: &str, #[case] expected: Option<CaseRule>) {
    assert_eq!(CaseRule::from_name(raw), expected);
    assert_eq!(CaseRule::ALL_NAMES.len(), 8);
}

#[cfg(any(
    feature = "builder",
    feature = "enum-str",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
#[rstest]
fn sets_default_crate_path() {
    assert_eq!(naming::CRATE_PATH, "::bok");
}

#[cfg(any(
    feature = "with",
    feature = "getter",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
#[rstest]
#[case::bool_prim("bool", Some(LeafClass::Bool))]
#[case::u64_prim("u64", Some(LeafClass::CopyPrim))]
#[case::duration_prim("Duration", Some(LeafClass::CopyPrim))]
#[case::owned_string("String", Some(LeafClass::OwnedString))]
#[case::owned_path("PathBuf", Some(LeafClass::OwnedPath))]
#[case::custom("CustomType", None)]
fn classifies_leaf_idents(#[case] name: &str, #[case] expected: Option<LeafClass>) {
    assert_eq!(leaf_class(name), expected);
}

#[cfg(any(feature = "with", feature = "builder"))]
#[rstest]
#[case::vec_seq("Vec", Some(ContainerArity::Sequence), Some(AppendMethod::Push))]
#[case::vec_deque(
    "VecDeque",
    Some(ContainerArity::Sequence),
    Some(AppendMethod::PushBack)
)]
#[case::btree_set(
    "BTreeSet",
    Some(ContainerArity::Sequence),
    Some(AppendMethod::InsertSet)
)]
#[case::btree_map("BTreeMap", Some(ContainerArity::Map), Some(AppendMethod::InsertMap))]
#[case::hash_map("HashMap", Some(ContainerArity::Map), Some(AppendMethod::InsertMap))]
#[case::unknown("Custom", None, None)]
fn classifies_containers_and_append_methods(
    #[case] name: &str,
    #[case] expected_arity: Option<ContainerArity>,
    #[case] expected_append: Option<AppendMethod>,
) {
    assert_eq!(container_arity(name), expected_arity);
    assert_eq!(append_method(name), expected_append);
}

#[cfg(any(feature = "with", feature = "getter", feature = "builder"))]
#[rstest]
#[case::self_reserved("self", true)]
#[case::host_allowed("host", false)]
fn checks_reserved_bare_identifiers(#[case] name: &str, #[case] expected: bool) {
    assert_eq!(is_reserved_bare(name), expected);
}

#[cfg(feature = "builder")]
#[rstest]
#[case::state_reserved("__bok_state", true)]
#[case::normal_allowed("state", false)]
fn checks_reserved_builder_fields(#[case] name: &str, #[case] expected: bool) {
    assert_eq!(is_reserved_builder_field(name), expected);
}

#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
#[rstest]
#[case::toml("toml", Some("toml"))]
#[case::yml("yml", Some("yaml"))]
#[case::json("json", Some("yaml"))]
#[case::unknown("xml", None)]
fn resolves_canonical_defaults_format(#[case] token: &str, #[case] expected: Option<&str>) {
    assert_eq!(format_canonical(token), expected);
    assert_eq!(DURATION_SPECS.len(), 6);
}
