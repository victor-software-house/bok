use indoc::indoc;
use insta::assert_snapshot;
use proc_macro2::TokenStream;
use rstest::{Context, rstest};
use syn::{File, parse2};

use super::expand_attr;
use crate::snapshot_case_settings;

fn render_attr(attr: &str, item: &str) -> String {
    let attr_tokens: TokenStream = attr.parse().expect("valid test attr tokens");
    let item_tokens: TokenStream = item.parse().expect("valid test item tokens");
    let expanded = expand_attr(attr_tokens, item_tokens).expect("macro expansion succeeds");
    let file: File = parse2(expanded).expect("expanded tokens parse as a Rust file");
    prettyplease::unparse(&file)
}

fn attr_error(attr: &str, item: &str) -> String {
    let attr_tokens: TokenStream = attr.parse().expect("valid test attr tokens");
    let item_tokens: TokenStream = item.parse().expect("valid test item tokens");
    expand_attr(attr_tokens, item_tokens)
        .expect_err("macro expansion must reject invalid input")
        .to_string()
}

#[test]
fn expands_free_fn_with_elided_lifetimes_and_defaults() {
    let output = render_attr(
        "",
        indoc! {r"
            /// Opens a connection.
            #[must_use]
            pub fn connect(
                /// Remote host.
                host: String,
                mut port: u16,
                allow_insecure: bool,
                prefix: &str,
                #[bok(default = 3_u8)] retries: u8,
                tag: Option<String>,
            ) -> &str {
                let _ = (host, &mut port, allow_insecure, retries, tag);
                prefix
            }
        "},
    );
    assert_snapshot!("fn_builder_free_fn_elided_and_defaults", output);
}

#[test]
fn expands_async_generic_free_fn_with_custom_names() {
    let output = render_attr(
        r#"builder_name = "FetchOp", state_mod = "fetch_state", start_fn = "start_fetch", finish_fn = "send", overwritable, crate = my_bok"#,
        indoc! {r"
            pub async fn fetch<'a, T: Clone, const N: usize>(
                label: &'a str,
                #[bok(iter)] headers: BTreeMap<String, String>,
                #[bok(map = |a: u16, b: u16| (a, b))] range: (u16, u16),
                #[bok(default)] fixed: [T; N],
            ) -> usize
            where
                T: Send,
            {
                let _ = (label, headers, range, fixed);
                N
            }
        "},
    );
    assert_snapshot!("fn_builder_async_generics_and_custom_names", output);
}

#[test]
fn expands_inherent_impl_methods_and_preserves_plain_methods() {
    let output = render_attr(
        "exact",
        indoc! {r#"
            impl<T: Clone> Client<T> where T: Send {
                /// Creates a new client.
                #[builder(finish_fn = "connect")]
                pub fn new(#[bok(into)] base_url: String, item: T) -> Self { Self { base_url, item } }
                #[bok::builder(overwritable)]
                pub async fn request<'a>(&self, path: &'a str, follow: bool) -> &str {
                    let _ = (path, follow); &self.base_url
                }
                #[builder]
                pub fn set_label(&mut self, label: &str) { self.base_url = label.to_owned(); }
                #[builder]
                pub fn into_inner(self) -> T { self.item }
                pub fn base_url(&self) -> &str { &self.base_url }
            }
        "#},
    );
    assert_snapshot!("fn_builder_inherent_impl_methods", output);
}

#[rstest]
#[case::const_async_rejected("const", "pub async fn bad(x: u8) -> u8 { x }")]
#[case::into_future_requires_async("into_future", "pub fn bad(x: u8) -> u8 { x }")]
#[case::extern_fn_rejected("", r#"pub extern "C" fn bad(x: u8) -> u8 { x }"#)]
#[case::struct_guided_to_derive("", "pub struct Config { pub port: u16 }")]
#[case::enum_rejected("", "pub enum Mode { Fast }")]
#[case::impl_without_builder_methods("", "impl Foo { pub fn plain(&self) {} }")]
#[case::duplicate_builder_attr_on_method(
    "",
    "impl Foo { #[builder] #[bok::builder] pub fn dup(&self) {} }"
)]
#[case::destructured_param_requires_rename("", "pub fn bad((a, b): (u8, u8)) -> u8 { a + b }")]
#[case::wildcard_param_requires_rename_skip_or_default("", "pub fn bad(_: u8) -> u8 { 1 }")]
#[case::to_builder_rejected_on_fn("no_to_builder", "pub fn bad(x: u8) -> u8 { x }")]
#[case::typo_option_suggests("overwritabel", "pub fn bad(x: u8) -> u8 { x }")]
#[case::invalid_finish_fn(r#"finish_fn = "123""#, "pub fn bad(x: u8) -> u8 { x }")]
#[case::name_value_method_builder_rejected(
    "",
    r#"impl Foo { #[builder = "bad"] pub fn bad(&self) {} }"#
)]
#[case::impl_level_builder_name_rejected(
    r#"builder_name = "Shared""#,
    "impl Foo { #[builder] pub fn a(&self) {} }"
)]
#[case::impl_level_state_mod_rejected(
    r#"state_mod = "shared""#,
    "impl Foo { #[builder] pub fn a(&self) {} }"
)]
#[case::impl_level_start_fn_rejected(
    r#"start_fn = "shared""#,
    "impl Foo { #[builder] pub fn a(&self) {} }"
)]
#[case::direct_field_rejected_on_fn(
    "",
    "fn bad(#[bok(field)] envs: Vec<String>) { let _ = envs; }"
)]
#[case::const_on_trait_impl_rejected(
    "",
    "impl Greeter for Friendly { #[builder(const)] fn greet(&self, x: u8) -> u8 { x } }"
)]
fn rejects_invalid_fn_builder_inputs_with_clear_diagnostics(
    #[context] ctx: Context,
    #[case] attr: &str,
    #[case] item: &str,
) {
    let err = attr_error(attr, item);
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(err));
}

#[rstest]
#[case::into_and_bool_param(
    r#"into, bool_param, setter_prefix = "set_", vis = pub(crate)"#,
    "fn f(a: u32, b: bool) -> (u32, bool) { (a, b) }"
)]
#[case::flag_and_no_setter_prefix(
    "flag, no_setter_prefix",
    "fn f(a: bool, b: Option<(&str, [&str; 2])>) -> Option<&str> { let _ = (a, b); None }"
)]
#[case::cow_elided_lifetime(
    "",
    "fn f<'a>(a: std::borrow::Cow<'_, str>, b: &'a [u8]) -> std::borrow::Cow<'_, str> { let _ = b; a }"
)]
#[case::self_inside_nested_types(
    "",
    "impl Client { #[builder] pub fn pair(&self, other: Option<(Self, &[Self])>) -> Option<(Self, &Self)> where Self: Clone { let _ = other; None } }"
)]
#[case::const_and_start_fn(
    "",
    "pub const fn sum(#[bok(start_fn)] base: u32, delta: u32) -> u32 { base + delta }"
)]
#[case::into_future_and_impl_trait(
    "into_future",
    r#"pub async fn send(msg: impl AsRef<str>, #[bok(rename = "pair")] (a, b): (u8, u8)) -> usize { msg.as_ref().len() + usize::from(a) + usize::from(b) }"#
)]
#[case::trait_impl_and_boxed_self(
    "",
    r#"impl Greeter for Friendly { #[builder(builder_name = "GreeterGreetBuilder")] fn greet(self: Box<Self>, name: &str) -> String { format!("{}: {name}", self.prefix) } }"#
)]
#[case::into_future_local_and_async_default(
    "into_future(local)",
    "pub async fn load(handle: Rc<u32>, #[bok(default = fallback().await)] extra: u32) -> u32 { *handle + extra }"
)]
#[case::elided_impl_and_rpit(
    "",
    "impl Borrowed<'_> { #[builder] pub fn items(&self, sep: char) -> impl Iterator<Item = &str> { self.raw.split(sep) } }"
)]
#[case::unsafe_and_track_caller(
    "",
    "#[track_caller] pub unsafe fn raw_add(a: u32, b: u32) -> u32 { a + b }"
)]
fn expands_additional_fn_options_and_nested_type_rewrites(
    #[context] ctx: Context,
    #[case] attr: &str,
    #[case] item: &str,
) {
    let rendered = render_attr(attr, item);
    snapshot_case_settings(&ctx).bind(|| assert_snapshot!(rendered));
}
