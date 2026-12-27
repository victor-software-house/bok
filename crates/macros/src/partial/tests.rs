//! Expansion and error snapshot tests for `#[derive(bok::Partial)]`.

use indoc::indoc;
use insta::assert_snapshot;
use rstest::{Context, rstest};
use syn::{DeriveInput, File, parse_str, parse2};

use super::expand_with_config;
use crate::config::CrateConfig;
use crate::snapshot_case_settings;

fn render_expansion(source: &str) -> String {
    render_with_config(source, &CrateConfig::default())
}

fn render_with_config(source: &str, config: &CrateConfig) -> String {
    let input: DeriveInput = parse_str(source).expect("valid Rust struct");
    let tokens = expand_with_config(&input, config).expect("Partial expansion succeeds");
    let file: File = parse2(tokens).expect("expanded Rust parses");
    prettyplease::unparse(&file)
}

fn expand_error(source: &str) -> String {
    let input: DeriveInput = parse_str(source).expect("valid Rust item");
    expand_with_config(&input, &CrateConfig::default())
        .expect_err("expected compile error")
        .to_string()
}

#[test]
fn expands_basic_partial_flattening_options_and_nested() {
    let output = render_expansion(indoc! {"
        #[derive(Partial)]
        #[bok(partial(derive(Clone, Debug, PartialEq, Eq)))]
        pub struct ServiceConfig {
            /// Target hostname.
            pub host: String,
            pub port: u16,
            pub tls_ca: Option<PathBuf>,
            #[bok(partial(nested))]
            pub http: net::HttpConfig,
            #[bok(partial(skip))]
            pub runtime_id: u64,
        }
    "});
    assert_snapshot!("partial_basic_flattened_and_nested", output);
}

#[test]
fn expands_custom_name_wrap_option_attrs_generics_and_deprecated() {
    let output = render_expansion(indoc! {r#"
        #[derive(Partial)]
        #[deprecated = "use V2"]
        #[bok(partial(
            name = "ConfigPatch",
            vis = pub(crate),
            no_default,
            wrap_option,
            derive(Clone, Debug),
            attr(serde(default, deny_unknown_fields))
        ))]
        pub struct Config<'a, T: Clone, const N: usize> {
            pub label: &'a str,
            pub maybe_tag: Option<String>,
            #[bok(partial(flatten_option, attr(serde(alias = "owner_name"))))]
            pub owner: Option<String>,
            #[bok(partial(nested = CustomChildPatch<T>))]
            pub child: Child<T>,
            #[cfg(feature = "extra")]
            pub fixed: [u8; N],
        }
    "#});
    assert_snapshot!("partial_custom_name_wrap_option_and_attrs", output);
}

#[test]
fn expands_empty_and_all_skipped_struct_cleanly() {
    let output = render_expansion(indoc! {"
        #[derive(Partial)]
        pub struct AllSkipped {
            #[bok(partial(skip))]
            pub internal: u64,
        }
    "});
    assert_snapshot!("partial_all_skipped", output);
}

#[test]
fn expands_partial_field_selection() {
    let only_named = render_expansion(indoc! {"
        #[derive(Partial)]
        #[bok(partial(only(host, port)))]
        pub struct OnlySelected {
            pub host: String,
            pub port: u16,
            pub runtime_id: u64,
        }
    "});
    assert_snapshot!("partial_selection_only_named", only_named);

    let except_named = render_expansion(indoc! {"
        #[derive(Partial)]
        #[bok(partial(except(runtime_id)))]
        pub struct ExceptSelected {
            pub host: String,
            pub runtime_id: u64,
        }
    "});
    assert_snapshot!("partial_selection_except", except_named);
}

#[test]
fn expands_with_crate_config_prefix_suffix_and_derives() {
    let manifest = indoc! {r#"
        [package]
        name = "demo"
        version = "0.1.0"

        [package.metadata.bok.partial]
        no_prefix = true
        suffix = "Patch"
        wrap_option = true
        derives = ["Clone", "Debug", "PartialEq", "Eq"]
    "#};
    let config = CrateConfig::parse_metadata_str(manifest, "Cargo.toml").expect("valid config");
    let output = render_with_config(
        indoc! {"
            #[derive(Partial)]
            pub struct Settings {
                pub retries: u8,
                pub endpoint: Option<String>,
                #[bok(partial(nested))]
                pub nested: ChildSettings,
            }
        "},
        &config,
    );
    assert_snapshot!("partial_crate_config_suffix_and_derives", output);
}

#[test]
fn expands_field_only_deprecated_without_target_expect() {
    let output = render_expansion(indoc! {r#"
        #[derive(Partial)]
        pub struct FieldDep {
            #[deprecated = "use new_port"]
            pub old_port: u16,
            pub new_port: u16,
        }
    "#});
    assert_snapshot!("partial_field_only_deprecated", output);
}

#[test]
fn scoped_vis_and_default_override_top_level_in_either_order() {
    let top_first = render_expansion(indoc! {"
        #[derive(Partial)]
        #[bok(vis = pub, no_default, partial(vis = pub(crate), default))]
        pub struct OrderCheck {
            #[bok(partial(vis = pub(crate)))]
            pub host: String,
        }
    "});
    let scoped_first = render_expansion(indoc! {"
        #[derive(Partial)]
        #[bok(partial(vis = pub(crate), default), vis = pub, no_default)]
        pub struct OrderCheck {
            #[bok(partial(vis = pub(crate)))]
            pub host: String,
        }
    "});
    assert_eq!(top_first, scoped_first);
    assert_snapshot!("partial_scoped_overrides_top_level", top_first);
}

#[rstest]
#[case::enum_rejected("pub enum Mode { A, B }")]
#[case::tuple_struct_rejected("pub struct Pair(pub u8, pub u8);")]
#[case::unit_struct_rejected("pub struct Marker;")]
#[case::name_and_prefix_conflict(
    r#"#[bok(partial(name = "Patch", prefix = "My"))] pub struct Bad { pub a: u8 }"#
)]
#[case::derive_and_no_derive_conflict(
    "#[bok(partial(derive(Clone), no_derive))] pub struct Bad { pub a: u8 }"
)]
#[case::empty_derive_rejected("#[bok(partial(derive()))] pub struct Bad { pub a: u8 }")]
#[case::empty_attr_rejected("#[bok(partial(attr()))] pub struct Bad { pub a: u8 }")]
#[case::no_prefix_without_suffix_collides(
    "#[bok(partial(no_prefix))] pub struct Bad { pub a: u8 }"
)]
#[case::nested_on_option_rejected(
    "pub struct Bad { #[bok(partial(nested))] pub child: Option<Child> }"
)]
#[case::nested_and_skip_conflict(
    "pub struct Bad { #[bok(partial(skip, nested))] pub child: Child }"
)]
#[case::nested_and_wrap_option_conflict(
    "pub struct Bad { #[bok(partial(nested, wrap_option))] pub child: Child }"
)]
#[case::nested_non_path_requires_explicit_type(
    "pub struct Bad { #[bok(partial(nested))] pub pair: (u8, u8) }"
)]
#[case::nested_scope_inside_partial_rejected(
    "#[bok(partial(with(nested)))] pub struct Bad { pub a: u8 }"
)]
#[case::unknown_partial_option_suggests(
    "#[bok(partial(wrap_optionx))] pub struct Bad { pub a: u8 }"
)]
#[case::unused_type_param_after_skip(
    "pub struct Bad<T> { #[bok(partial(skip))] pub skipped: T, pub a: u8 }"
)]
#[case::unused_lifetime_after_skip(
    "pub struct Bad<'a> { #[bok(partial(skip))] pub skipped: &'a str, pub a: u8 }"
)]
#[case::unused_type_param_after_custom_nested(
    "pub struct Bad<T> { #[bok(partial(nested = ConcretePatch))] pub child: Child<T> }"
)]
#[case::unused_type_param_shadowed_by_path_tail(
    "pub struct Bad<T> { #[bok(partial(skip))] pub skipped: T, pub other: module::T }"
)]
#[case::unused_type_param_shadowed_by_assoc_binding(
    "pub struct Bad<Item> { #[bok(partial(skip))] pub skipped: Item, pub iter: Box<dyn Iterator<Item = u8>> }"
)]
#[case::unscoped_skip_rejected("pub struct Bad { #[bok(skip)] pub a: u8 }")]
#[case::unscoped_field_vis_rejected("pub struct Bad { #[bok(vis = pub)] pub a: u8 }")]
fn rejects_invalid_partial_inputs(#[context] ctx: Context, #[case] source: &str) {
    let err = expand_error(source);
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(err));
}

#[test]
fn accepts_generics_inside_groups_fn_ptrs_and_trait_objects() {
    let output = render_expansion(indoc! {"
        #[derive(Partial)]
        pub struct Complex<'a, T, U> {
            pub cb: fn(input: T) -> &'a [U; 4],
            pub iter: Box<dyn Iterator<Item = T> + 'a>,
        }
    "});
    assert_snapshot!("partial_complex_generics", output);
}
