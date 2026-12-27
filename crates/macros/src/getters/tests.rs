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

#[test]
fn expands_smart_borrowed_views_and_overrides() {
    let output = render_expansion(indoc! {"
        #[derive(Getters)]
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
            #[bok(skip)] secret: String,
        }
    "});
    assert_snapshot!("getters_smart_views_and_overrides", output);
}

#[test]
fn expands_scoped_options_custom_prefix_and_mut_opt_out() {
    let output = render_expansion(indoc! {r#"
        #[derive(Getters)]
        #[bok(mut, exact, with(prefix = "set_"), getters(vis = pub(crate)), defaults(file = "cfg.toml"))]
        pub struct Record<T> {
            #[bok(no_mut)]
            id: u64,
            #[bok(getters(rename = "tag", prefix = "read_"))]
            r#type: String,
            #[bok(getters(skip))]
            hidden: usize,
            payload: T,
        }
    "#});
    assert_snapshot!("getters_scoped_mut_and_visibility", output);
}

#[test]
fn expands_suffix_cfg_and_deprecated_getters() {
    let output = render_expansion(indoc! {r#"
        #[deprecated(since = "0.0.1", note = "use NextRecord")]
        #[derive(Getters)]
        #[bok(getters(suffix = "_val"), mut)]
        pub struct Suffixed {
            port: u16,
            #[bok(getters(no_suffix))]
            raw_port: u16,
            #[cfg(feature = "extra")]
            host: String,
        }
    "#});
    assert_snapshot!("getters_suffix_cfg_and_deprecated", output);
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
#[case::reserved_bare_self_stem(r#"pub struct Bad { #[bok(rename = "self")] pub count: u32 }"#)]
#[case::reserved_bare_super_stem(r#"pub struct Bad { #[bok(rename = "super")] pub count: u32 }"#)]
#[case::reserved_bare_self_type_stem(
    r#"pub struct Bad { #[bok(rename = "Self")] pub count: u32 }"#
)]
#[case::typo_option_suggests("pub struct Bad { #[bok(derefx)] pub count: u32 }")]
#[case::unscoped_prefix_rejected(r#"#[bok(prefix = "get_")] pub struct Bad { pub port: u16 }"#)]
#[case::unscoped_suffix_rejected(r#"#[bok(suffix = "_val")] pub struct Bad { pub port: u16 }"#)]
#[case::empty_suffix_rejected(r#"#[bok(getters(suffix = ""))] pub struct Bad { pub port: u16 }"#)]
#[case::invalid_suffix(r#"#[bok(getters(suffix = "-bad"))] pub struct Bad { pub port: u16 }"#)]
fn rejects_invalid_inputs_with_clear_diagnostics(#[context] ctx: Context, #[case] source: &str) {
    let err = expand_error(source);
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(err));
}
