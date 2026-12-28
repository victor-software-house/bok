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

#[rstest]
#[case::smart_views_and_overrides(indoc! {"
    #[derive(Getter)]
    pub struct Config<'a> {
        /// Request timeout.
        timeout: Duration,
        host: String,
        ca_bundle: PathBuf,
        ports: Vec<u16>,
        user_agent: Option<String>,
        retries: Option<u8>,
        label: &'a str,
        #[bok(copy)] mode: OutputFormat,
        #[bok(ref)] raw_host: String,
        #[bok(deref)] boxed: Box<str>,
        #[bok(mut)] headers: BTreeMap<String, String>,
        #[bok(getter(skip))] secret: String,
    }
"})]
#[case::scoped_mut_and_visibility(indoc! {r#"
    #[derive(Getter)]
    #[bok(mut, exact, with(prefix = "set_"), getter(vis = pub(crate)), defaults(file = "cfg.toml"))]
    pub struct Record<T> {
        #[bok(no_mut)]
        id: u64,
        #[bok(getter(rename = "tag", prefix = "read_"))]
        r#type: String,
        #[bok(getter(skip))]
        hidden: usize,
        payload: T,
    }
"#})]
#[case::suffix_cfg_and_deprecated(indoc! {r#"
    #[deprecated(since = "0.0.1", note = "use NextRecord")]
    #[derive(Getter)]
    #[bok(getter(suffix = "_val"), mut)]
    pub struct Suffixed {
        port: u16,
        #[bok(getter(no_suffix))]
        raw_port: u16,
        #[cfg(feature = "extra")]
        host: String,
    }
"#})]
#[case::selection_only_named(indoc! {r#"
    #[derive(Getter)]
    #[bok(getter(only(id, html_url)))]
    pub struct ReleaseRecord {
        pub id: u64,
        #[bok(getter(rename = "url"))]
        pub html_url: String,
        pub tag_name: String,
        pub draft: bool,
    }
"#})]
#[case::selection_only_marked(indoc! {r#"
    #[derive(Getter)]
    #[bok(getter(only))]
    pub struct MarkedRecord {
        #[bok(getter)]
        pub id: u64,
        #[bok(getter(rename = "url"))]
        pub html_url: String,
        pub tag_name: String,
    }
"#})]
#[case::selection_except(indoc! {"
    #[derive(Getter)]
    #[bok(getter(except(secret, token)))]
    pub struct ExceptRecord {
        pub host: String,
        pub secret: String,
        pub token: String,
    }
"})]
fn expands_getter_scenarios(#[context] ctx: Context, #[case] source: &str) {
    let output = render_expansion(source);
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(output));
}

#[rstest]
#[case::enum_rejected("pub enum Mode { Fast }")]
#[case::tuple_struct_rejected("pub struct Wrapper(pub u32);")]
#[case::unit_struct_rejected("pub struct Marker;")]
#[case::union_rejected("pub union Raw { a: u32 }")]
#[case::conflicting_copy_ref("pub struct Bad { #[bok(copy, ref)] pub count: u32 }")]
#[case::conflicting_mut_no_mut("pub struct Bad { #[bok(mut, no_mut)] pub count: u32 }")]
#[case::conflicting_struct_copy_deref("#[bok(copy, deref)] pub struct Bad { pub count: u32 }")]
#[case::conflicting_struct_mut_no_mut("#[bok(mut, no_mut)] pub struct Bad { pub count: u32 }")]
#[case::reserved_bare_self_stem(
    r#"pub struct Bad { #[bok(getter(rename = "self"))] pub count: u32 }"#
)]
#[case::reserved_bare_super_stem(
    r#"pub struct Bad { #[bok(getter(rename = "super"))] pub count: u32 }"#
)]
#[case::reserved_bare_self_type_stem(
    r#"pub struct Bad { #[bok(getter(rename = "Self"))] pub count: u32 }"#
)]
#[case::typo_option_suggests("pub struct Bad { #[bok(derefx)] pub count: u32 }")]
#[case::unscoped_prefix_rejected(r#"#[bok(prefix = "get_")] pub struct Bad { pub port: u16 }"#)]
#[case::unscoped_suffix_rejected(r#"#[bok(suffix = "_val")] pub struct Bad { pub port: u16 }"#)]
#[case::unscoped_skip_rejected("pub struct Bad { #[bok(skip)] pub port: u16 }")]
#[case::unscoped_rename_rejected(r#"pub struct Bad { #[bok(rename = "p")] pub port: u16 }"#)]
#[case::unscoped_vis_rejected("pub struct Bad { #[bok(vis = pub)] pub port: u16 }")]
#[case::unscoped_only_rejected("#[bok(only(port))] pub struct Bad { pub port: u16 }")]
#[case::empty_suffix_rejected(r#"#[bok(getter(suffix = ""))] pub struct Bad { pub port: u16 }"#)]
#[case::invalid_suffix(r#"#[bok(getter(suffix = "-bad"))] pub struct Bad { pub port: u16 }"#)]
#[case::selection_only_and_except_conflict(
    "#[bok(getter(only(a), except(b)))] pub struct Bad { pub a: u8, pub b: u8 }"
)]
#[case::selection_empty_only_list("#[bok(getter(only()))] pub struct Bad { pub a: u8 }")]
#[case::selection_unknown_field_suggests(
    "#[bok(getter(only(portx)))] pub struct Bad { pub port: u16 }"
)]
#[case::selection_duplicate_field("#[bok(getter(only(a, a)))] pub struct Bad { pub a: u8 }")]
#[case::selection_only_marked_selects_none("#[bok(getter(only))] pub struct Bad { pub a: u8 }")]
#[case::selection_skip_conflicts_with_only(
    "#[bok(getter(only(a)))] pub struct Bad { #[bok(getter(skip))] pub a: u8 }"
)]
#[case::selection_bare_marker_without_only("pub struct Bad { #[bok(getter)] pub a: u8 }")]
fn rejects_invalid_inputs_with_clear_diagnostics(#[context] ctx: Context, #[case] source: &str) {
    let err = expand_error(source);
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(err));
}
