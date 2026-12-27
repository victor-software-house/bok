use super::*;

#[test]
fn generated_defaults_tables_cover_known_types_and_names() {
    #[cfg(any(
        feature = "builder",
        feature = "enum-str",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    assert_eq!(naming::CRATE_PATH, "::bok");
    assert_eq!(CaseRule::from_name("kebab-case"), Some(CaseRule::Kebab));
    assert_eq!(CaseRule::from_name("UPPERCASE"), Some(CaseRule::Upper));
    assert_eq!(CaseRule::from_name("unknown"), None);
    assert_eq!(CaseRule::ALL_NAMES.len(), 8);

    #[cfg(any(
        feature = "with",
        feature = "getters",
        feature = "builder",
        feature = "defaults-toml",
        feature = "defaults-yaml"
    ))]
    {
        assert_eq!(leaf_class("bool"), Some(LeafClass::Bool));
        assert_eq!(leaf_class("u64"), Some(LeafClass::CopyPrim));
        assert_eq!(leaf_class("Duration"), Some(LeafClass::CopyPrim));
        assert_eq!(leaf_class("String"), Some(LeafClass::OwnedString));
        assert_eq!(leaf_class("PathBuf"), Some(LeafClass::OwnedPath));
        assert_eq!(leaf_class("CustomType"), None);
    }

    #[cfg(any(feature = "with", feature = "builder"))]
    {
        assert_eq!(container_arity("Vec"), Some(ContainerArity::Sequence));
        assert_eq!(container_arity("BTreeMap"), Some(ContainerArity::Map));
        assert_eq!(append_method("Vec"), Some(AppendMethod::Push));
        assert_eq!(append_method("VecDeque"), Some(AppendMethod::PushBack));
        assert_eq!(append_method("BTreeSet"), Some(AppendMethod::InsertSet));
        assert_eq!(append_method("HashMap"), Some(AppendMethod::InsertMap));
    }

    #[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
    {
        assert!(is_reserved_bare("self"));
        assert!(!is_reserved_bare("host"));
    }

    #[cfg(feature = "builder")]
    {
        assert!(is_reserved_builder_field("__bok_state"));
        assert!(!is_reserved_builder_field("state"));
    }

    #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
    {
        assert_eq!(format_canonical("toml"), Some("toml"));
        assert_eq!(format_canonical("yml"), Some("yaml"));
        assert_eq!(format_canonical("json"), Some("yaml"));
        assert_eq!(DURATION_SPECS.len(), 6);
    }
}
