use rstest::rstest;
#[cfg(feature = "defaults-toml")]
use toml_edit::Document;

#[cfg(any(feature = "with", feature = "builder"))]
use super::ContainerArity;
#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use super::LeafClass;
use super::MacroDefaults;
use super::parser::parse_static_toml;
use crate::assets::DEFAULTS_TOML;

#[cfg(any(
    feature = "with",
    feature = "getters",
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
#[rstest]
#[case::bool_prim("bool", Some(LeafClass::Bool))]
#[case::duration("Duration", Some(LeafClass::CopyPrim))]
#[case::ip_addr("IpAddr", Some(LeafClass::CopyPrim))]
#[case::string("String", Some(LeafClass::OwnedString))]
#[case::path_buf("PathBuf", Some(LeafClass::OwnedPath))]
#[case::custom("CustomStruct", None)]
fn classifies_declarative_leaves(#[case] name: &str, #[case] expected: Option<LeafClass>) {
    assert_eq!(MacroDefaults::get().leaf_class(name), expected);
}

#[cfg(any(feature = "with", feature = "builder"))]
#[rstest]
#[case::vec("Vec", Some(ContainerArity::Sequence))]
#[case::btree_set("BTreeSet", Some(ContainerArity::Sequence))]
#[case::btree_map("BTreeMap", Some(ContainerArity::Map))]
#[case::hash_map("HashMap", Some(ContainerArity::Map))]
#[case::other("Option", None)]
fn classifies_declarative_containers(#[case] name: &str, #[case] expected: Option<ContainerArity>) {
    assert_eq!(MacroDefaults::get().container_arity(name), expected);
}

#[cfg(any(feature = "with", feature = "getters", feature = "builder"))]
#[rstest]
#[case::kw_self("self", true)]
#[case::kw_self_ty("Self", true)]
#[case::kw_super("super", true)]
#[case::kw_crate("crate", true)]
#[case::underscore("_", true)]
#[case::normal("label", false)]
fn identifies_reserved_bare_names(#[case] name: &str, #[case] expected: bool) {
    assert_eq!(MacroDefaults::get().is_reserved_bare(name), expected);
}

#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
#[rstest]
#[case::toml("toml", Some("toml"))]
#[case::yaml("yaml", Some("yaml"))]
#[case::yml("yml", Some("yaml"))]
#[case::json("json", Some("yaml"))]
#[case::unknown("xml", None)]
fn resolves_declarative_format_aliases(#[case] ext: &str, #[case] expected: Option<&str>) {
    assert_eq!(MacroDefaults::get().format_canonical(ext), expected);
}

#[test]
fn loads_naming_options_and_duration_tables() {
    assert!(
        parse_static_toml(DEFAULTS_TOML).is_some(),
        "embedded defaults.toml must parse cleanly without external deps"
    );
    #[cfg(feature = "defaults-toml")]
    assert!(
        Document::parse(DEFAULTS_TOML).is_ok(),
        "embedded defaults.toml must also remain valid TOML"
    );
    let table = MacroDefaults::get();
    #[cfg(feature = "builder")]
    {
        assert_eq!(table.naming.crate_path, "::bok");
        assert_eq!(table.naming.builder_suffix, "Builder");
        assert_eq!(table.naming.state_mod_suffix, "_builder");
        assert_eq!(table.naming.state_param, "__BokState");
        assert_eq!(table.naming.call_fn_prefix, "__bok_call_");
        assert_eq!(table.naming.start_fn, "builder");
        assert_eq!(table.naming.finish_fn, "build");
        assert_eq!(table.naming.fn_finish_fn, "call");
        assert_eq!(table.naming.to_builder_fn, "to_builder");
        assert!(table.is_reserved_builder_field("__bok_state"));
        assert!(table.is_reserved_builder_field("__bok_receiver"));
        assert!(!table.is_reserved_builder_field("host"));
        assert!(table.is_known_struct_opt("builder_name"));
        assert!(table.is_known_field_opt("overwritable"));
        assert!(
            table
                .options
                .fn_builder_opts
                .iter()
                .any(|s| s == "finish_fn")
        );
    }
    #[cfg(feature = "with")]
    {
        assert_eq!(table.naming.with_prefix, "with_");
        assert_eq!(table.naming.clear_prefix, "without_");
        assert_eq!(table.naming.maybe_prefix, "maybe_");
    }
    #[cfg(feature = "getters")]
    {
        assert_eq!(table.naming.getters_prefix, "");
        assert_eq!(table.naming.mut_suffix, "_mut");
    }
    #[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
    {
        assert_eq!(table.naming.defaults_const, "DEFAULTS");
        assert_eq!(table.naming.defaults_fn, "defaults");
        let suffixes: Vec<&str> = table
            .duration_specs()
            .iter()
            .map(|spec| spec.suffix.as_str())
            .collect();
        assert_eq!(suffixes, &["ns", "us", "ms", "s", "m", "h"]);
    }
    #[cfg(feature = "enum-str")]
    {
        assert!(table.options.case_styles.iter().any(|s| s == "kebab-case"));
        assert!(table.options.enum_opts.iter().any(|s| s == "rename_all"));
        assert!(table.options.variant_opts.iter().any(|s| s == "alias"));
    }
}
