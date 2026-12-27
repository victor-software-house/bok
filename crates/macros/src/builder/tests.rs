use std::fs;
use std::path::PathBuf;

use indoc::indoc;
use insta::assert_snapshot;
use proc_macro2::TokenStream;
use quote::ToTokens;
use rstest::{Context, rstest};
use syn::{File, Visibility, parse_str, parse2};

use super::expand_derive;
use super::state_mod::child_vis;
use crate::snapshot_case_settings;

fn render_expansion(source: &str) -> String {
    let tokens: TokenStream = source.parse().expect("valid test Rust input");
    let expanded = expand_derive(tokens).expect("macro expansion succeeds");
    let file: File = parse2(expanded).expect("expanded tokens parse as a Rust file");
    prettyplease::unparse(&file)
}

fn expand_error(source: &str) -> String {
    let tokens: TokenStream = source.parse().expect("valid test Rust input");
    expand_derive(tokens)
        .expect_err("macro expansion must reject invalid input")
        .to_string()
}

#[test]
fn expands_basic_builder_with_smart_defaults_and_to_builder() {
    let output = render_expansion(indoc! {r"
        #[derive(Builder)]
        pub struct ClientConfig {
            /// Target hostname.
            pub host: String,
            pub port: u16,
            pub allow_private_hosts: bool,
            pub user_agent: Option<String>,
            #[bok(default = 3_u8)]
            pub retries: u8,
            #[bok(nested)]
            pub tls: TlsConfig,
            #[bok(iter)]
            pub headers: BTreeMap<String, String>,
            #[bok(builder(skip))]
            pub internal_id: usize,
        }
    "});
    assert_snapshot!("builder_basic_and_to_builder", output);
}

#[test]
fn expands_generics_lifetimes_const_params_and_overrides() {
    let output = render_expansion(indoc! {r"
        #[derive(Builder)]
        #[bok(overwritable, exact, bool_param)]
        pub(crate) struct Frame<'a, T: Clone, const N: usize>
        where
            T: Send,
        {
            pub label: &'a str,
            #[bok(into)]
            pub tag: String,
            pub active: bool,
            #[bok(map = |a: u16, b: u16| (a, b))]
            pub range: (u16, u16),
            #[bok(iter)]
            pub items: Vec<T>,
            #[bok(nested)]
            pub extra: Option<Extra>,
            #[bok(default)]
            pub fixed: [u8; N],
        }
    "});
    assert_snapshot!("builder_generics_lifetimes_const_and_overrides", output);
}

#[rstest]
fn expands_custom_names_no_to_builder_and_scoped_options(
    #[files("tests/fixtures/builder_custom_names.rs")] path: PathBuf,
) {
    let src = fs::read_to_string(&path).expect("reads builder_custom_names fixture");
    let output = render_expansion(&src);
    assert_snapshot!("builder_custom_names_no_to_builder_and_scoped", output);
}

#[test]
fn expands_start_fn_getters_derives_on_rules_const_and_default_impl() {
    let output = render_expansion(indoc! {r#"
        #[derive(Builder)]
        #[bok(derive(Clone, Debug, PartialEq, Eq), on(String, into), builder(getter))]
        pub struct Request {
            #[bok(start_fn)]
            pub method: String,
            #[bok(required)]
            pub trace_id: Option<String>,
            #[bok(each(name = "add_tag", into))]
            pub tags: Vec<String>,
            pub dry_run: bool,
        }
    "#});
    assert_snapshot!("builder_parity_features", output);
}

#[test]
fn expands_optional_builder_getters_for_all_view_shapes() {
    let output = render_expansion(indoc! {"
        #[derive(Builder)]
        #[bok(builder(getter))]
        pub struct Views {
            pub label: Option<String>,
            pub path: Option<PathBuf>,
            pub bytes: Option<Vec<u8>>,
            pub count: Option<u8>,
            #[bok(builder(getter(deref)))]
            pub boxed: Option<Box<str>>,
            pub custom: Option<Custom>,
            #[bok(default)]
            pub timeout: Duration,
            #[bok(default, builder(getter(deref)))]
            pub title: Box<str>,
        }
    "});
    assert_snapshot!("builder_optional_getter_view_shapes", output);
}

#[test]
fn expands_const_builder_getter_variants_cfg_and_type_patterns() {
    let const_out = render_expansion(indoc! {r#"
        #[deprecated(since = "0.0.1", note = "use NextConst")]
        #[derive(Builder)]
        #[bok(const, builder(getter), default, derive(Clone, Debug, PartialEq, Eq))]
        pub struct ConstCfg {
            #[bok(default = 80_u16)]
            pub port: u16,
            pub tls: bool,
            pub tag: Option<&'static str>,
            #[cfg(feature = "extra")]
            #[bok(default = 1_u8)]
            pub extra: u8,
        }
    "#});
    assert_snapshot!("builder_const_getters_cfg_and_default_impl", const_out);

    let getters_out = render_expansion(indoc! {r#"
        #[derive(Builder)]
        #[bok(builder(getter), on(&str, exact), on([u8], exact), on((u8, u16), exact))]
        pub struct GetterModes<'a> {
            #[bok(field)]
            pub local_buf: Vec<String>,
            #[bok(builder(getter(name = "read_label", ref)))]
            pub label: &'a str,
            #[bok(builder(getter(copy)))]
            pub mode: CustomCopy,
            #[bok(builder(getter(deref)))]
            pub boxed: Box<str>,
            #[bok(builder(getter(ref)))]
            pub raw_opt: Option<String>,
            #[bok(builder(no_getter))]
            pub hidden: u8,
        }
    "#});
    assert_snapshot!("builder_getter_modes_and_on_patterns", getters_out);

    let on_out = render_expansion(indoc! {r"
        #[derive(Builder)]
        #[bok(
            builder(getter),
            on([u8; 2], exact),
            on(Option<_>, overwritable),
            on(Vec<_>, iter, into),
            on(_, default)
        )]
        pub struct OnPatternModes {
            pub opt_vec: Option<Vec<u8>>,
            pub opt_path: Option<PathBuf>,
            pub opt_num: Option<u16>,
            pub items: Vec<String>,
            pub bytes: [u8; 2],
        }
    "});
    assert_snapshot!("builder_on_patterns_and_opt_getters", on_out);
}

#[test]
fn expands_builder_field_selection() {
    let only_named = render_expansion(indoc! {"
        #[derive(Builder)]
        #[bok(builder(only(host, port)))]
        pub struct SelectedBuilder {
            pub host: String,
            pub port: u16,
            pub internal_id: usize,
            #[bok(default = 7_u8)]
            pub version: u8,
        }
    "});
    assert_snapshot!("builder_selection_only_named", only_named);
}

#[rstest]
#[case::public("pub", 1, "pub")]
#[case::public_nested("pub", 2, "pub")]
#[case::inherited("", 1, "pub (super)")]
#[case::inherited_nested("", 2, "pub (in super :: super)")]
#[case::pub_crate("pub(crate)", 1, "pub (crate)")]
#[case::pub_self("pub(self)", 1, "pub (in super)")]
#[case::pub_super("pub(super)", 1, "pub (in super :: super)")]
#[case::pub_in_super("pub(in super::foo)", 2, "pub (in super :: super :: super :: foo)")]
#[case::pub_in_crate("pub(in crate::foo)", 2, "pub (in crate :: foo)")]
fn computes_exact_child_visibility(
    #[case] input: &str,
    #[case] depth: usize,
    #[case] expected: &str,
) {
    let vis: Visibility = parse_str(input).expect("valid visibility");
    let computed = child_vis(&vis, depth).into_token_stream().to_string();
    assert_eq!(computed, expected);
}

#[rstest]
#[case::enum_rejected("pub enum Mode { Fast }")]
#[case::tuple_struct_rejected("pub struct Wrapper(pub u32);")]
#[case::unit_struct_rejected("pub struct Marker;")]
#[case::union_rejected("pub union Raw { a: u32 }")]
#[case::conflicting_to_builder_opts(
    r#"#[bok(to_builder_fn = "a", no_to_builder)] pub struct Bad { pub x: u8 }"#
)]
#[case::invalid_builder_name(r#"#[bok(builder_name = "123")] pub struct Bad { pub x: u8 }"#)]
#[case::flag_on_non_bool("pub struct Bad { #[bok(flag)] pub count: u32 }")]
#[case::iter_on_non_collection("pub struct Bad { #[bok(iter)] pub count: u32 }")]
#[case::untyped_custom_map("pub struct Bad { #[bok(map = |x| x)] pub count: u32 }")]
#[case::reserved_bare_self_rename(
    r#"pub struct Bad { #[bok(builder(rename = "self"))] pub count: u32 }"#
)]
#[case::slot_collision("pub struct Bad { pub foo_bar: u8, pub fooBar: u8 }")]
#[case::typo_struct_option("#[bok(overwritabel)] pub struct Bad { pub count: u32 }")]
#[case::typo_field_option("pub struct Bad { #[bok(defaltx)] pub count: u32 }")]
#[case::reserved_bok_state_field("pub struct Bad { pub __bok_state: u8 }")]
#[case::reserved_direct_field("pub struct Bad { #[bok(field)] pub __bok_state: u8 }")]
#[case::direct_field_with_default("pub struct Bad { #[bok(field, default)] pub items: Vec<u8> }")]
#[case::direct_field_with_skip(
    "pub struct Bad { #[bok(field, builder(skip))] pub items: Vec<u8> }"
)]
#[case::direct_field_with_into("pub struct Bad { #[bok(field, into)] pub items: Vec<u8> }")]
#[case::start_fn_with_default("pub struct Bad { #[bok(start_fn, default)] pub x: u8 }")]
#[case::required_with_default("pub struct Bad { #[bok(required, default)] pub x: Option<u8> }")]
#[case::required_with_skip("pub struct Bad { #[bok(required, builder(skip))] pub x: Option<u8> }")]
#[case::default_impl_missing_default("#[bok(default)] pub struct Bad { pub x: u8 }")]
#[case::const_with_into("#[bok(const)] pub struct Bad { #[bok(into)] pub s: &'static str }")]
#[case::const_with_heap_field("#[bok(const)] pub struct Bad { pub s: String }")]
#[case::const_with_bare_default("#[bok(const)] pub struct Bad { #[bok(default)] pub x: u8 }")]
#[case::const_with_each(r#"#[bok(const)] pub struct Bad { #[bok(each = "add")] pub xs: Vec<u8> }"#)]
#[case::const_with_nested("#[bok(const)] pub struct Bad { #[bok(nested)] pub c: C }")]
#[case::on_missing_opts("#[bok(on(String))] pub struct Bad { pub s: String }")]
#[case::on_invalid_opt("#[bok(on(String, bogus))] pub struct Bad { pub s: String }")]
#[case::on_duplicate_opt("#[bok(on(String, into, exact))] pub struct Bad { pub s: String }")]
#[case::nested_inactive_scope("#[bok(with(getter(mut)))] pub struct Bad { pub x: u8 }")]
#[case::unknown_inactive_struct_opt("#[bok(with(bogus))] pub struct Bad { pub x: u8 }")]
#[case::nested_inactive_field_scope("pub struct Bad { #[bok(with(getter(skip)))] pub x: u8 }")]
#[case::unknown_inactive_field_opt("pub struct Bad { #[bok(with(bogus))] pub x: u8 }")]
#[case::unscoped_skip("pub struct Bad { #[bok(skip)] pub x: u8 }")]
#[case::unscoped_no_getter("pub struct Bad { #[bok(no_getter)] pub x: u8 }")]
#[case::method_collision_with_finish(
    r#"#[bok(finish_fn = "port")] pub struct Bad { pub port: u16 }"#
)]
#[case::entrypoint_collision_with_to_builder(
    r#"#[bok(start_fn = "dup", to_builder_fn = "dup")] pub struct Bad { pub port: u16 }"#
)]
#[case::ambiguous_builder_prefix(
    r#"#[bok(builder(prefix = "set_"))] pub struct Bad { pub port: u16 }"#
)]
#[case::ambiguous_builder_field_prefix(
    r#"pub struct Bad { #[bok(builder(prefix = "set_"))] pub port: u16 }"#
)]
#[case::unscoped_setter_prefix(
    r#"#[bok(setter_prefix = "set_")] pub struct Bad { pub port: u16 }"#
)]
#[case::duplicate_scoped_builder_setter_prefix(
    r#"#[bok(builder(setter_prefix = "a_", setter_prefix = "b_"))] pub struct Bad { pub port: u16 }"#
)]
#[case::empty_setter_prefix(
    r#"#[bok(builder(setter_prefix = ""))] pub struct Bad { pub port: u16 }"#
)]
fn rejects_invalid_inputs_with_clear_diagnostics(#[context] ctx: Context, #[case] source: &str) {
    let err = expand_error(source);
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(err));
}

#[rstest]
#[case::acronym_pair(&["a_b", "ab"], &["__bok_field_a_b", "__bok_field_ab"])]
#[case::leading_underscore_and_collision(
    &["_state", "state"],
    &["__bok_field_state", "__bok_field_state_2"]
)]
#[case::underscores_only(&["__", "field"], &["__bok_field_field", "__bok_field_field_2"])]
fn generates_unique_snake_case_storage_idents(#[case] inputs: &[&str], #[case] expected: &[&str]) {
    use std::collections::BTreeSet;

    use proc_macro2::Span;

    use super::spec::unique_storage_ident;

    let mut seen = BTreeSet::new();
    let actual: Vec<String> = inputs
        .iter()
        .map(|name| unique_storage_ident(name, &mut seen, Span::call_site()).to_string())
        .collect();
    assert_eq!(actual, expected);
}
