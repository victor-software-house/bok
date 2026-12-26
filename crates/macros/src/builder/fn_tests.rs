use indoc::indoc;
use insta::{Settings, assert_snapshot};
use proc_macro2::TokenStream;
use rstest::{Context, rstest};
use syn::{File, parse2};

use super::expand_attr;

fn case_settings(ctx: &Context) -> Settings {
    let mut settings = Settings::clone_current();
    if let Some(desc) = ctx.description {
        settings.set_snapshot_suffix(desc);
    }
    settings.set_prepend_module_to_snapshot(false);
    settings
}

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
                #[bok(iter_into)] headers: BTreeMap<String, String>,
                #[bok(with = |a: u16, b: u16| (a, b))] range: (u16, u16),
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
#[case::const_fn_rejected(
    "",
    "pub const fn bad(x: u8) -> u8 { x }",
    "`#[bok::builder]` does not support `const fn`"
)]
#[case::extern_fn_rejected(
    "",
    r#"pub extern "C" fn bad(x: u8) -> u8 { x }"#,
    "`#[bok::builder]` does not support `extern` functions"
)]
#[case::struct_guided_to_derive(
    "",
    "pub struct Config { pub port: u16 }",
    "use `#[derive(bok::Builder)]` on structs; `#[bok::builder]` is for functions and inherent `impl` blocks"
)]
#[case::enum_rejected(
    "",
    "pub enum Mode { Fast }",
    "`#[bok::builder]` only supports free functions and inherent `impl` blocks"
)]
#[case::trait_impl_rejected(
    "",
    "impl Default for Foo { fn default() -> Self { Foo } }",
    "`#[bok::builder]` only supports free functions and inherent `impl` blocks, not trait `impl` blocks"
)]
#[case::impl_without_builder_methods(
    "",
    "impl Foo { pub fn plain(&self) {} }",
    "no methods marked with `#[builder]` inside `#[bok::builder]` impl block"
)]
#[case::duplicate_builder_attr_on_method(
    "",
    "impl Foo { #[builder] #[bok::builder] pub fn dup(&self) {} }",
    "duplicate `#[builder]` attribute on method"
)]
#[case::destructured_param_rejected(
    "",
    "pub fn bad((a, b): (u8, u8)) -> u8 { a + b }",
    "`#[bok::builder]` parameters must be simple identifiers"
)]
#[case::impl_trait_param_rejected(
    "",
    "pub fn bad(x: impl Copy) -> bool { let _ = x; true }",
    "`impl Trait` parameter types are not supported in `#[bok::builder]`; use a named generic type parameter instead"
)]
#[case::arbitrary_self_receiver_rejected(
    "",
    "impl Foo { #[builder] pub fn bad(self: Box<Self>) {} }",
    "`#[bok::builder]` does not support arbitrary `self: Type` receivers"
)]
#[case::to_builder_rejected_on_fn(
    "no_to_builder",
    "pub fn bad(x: u8) -> u8 { x }",
    "`to_builder_fn` and `no_to_builder` only apply to `#[derive(bok::Builder)]` on structs"
)]
#[case::typo_option_suggests(
    "overwritabel",
    "pub fn bad(x: u8) -> u8 { x }",
    "unknown `#[bok(overwritabel)]` option on builder; did you mean `overwritable`?"
)]
#[case::invalid_finish_fn(
    r#"finish_fn = "123""#,
    "pub fn bad(x: u8) -> u8 { x }",
    "`finish_fn` must be a valid Rust identifier: expected identifier"
)]
#[case::nested_impl_trait_rejected(
    "",
    "pub fn bad(x: Option<(u8, impl Copy)>) -> bool { let _ = x; true }",
    "`impl Trait` parameter types are not supported in `#[bok::builder]`; use a named generic type parameter instead"
)]
#[case::name_value_method_builder_rejected(
    "",
    r#"impl Foo { #[builder = "bad"] pub fn bad(&self) {} }"#,
    "expected `#[builder]` or `#[builder(...)]`"
)]
#[case::impl_level_builder_name_rejected(
    r#"builder_name = "Shared""#,
    "impl Foo { #[builder] pub fn a(&self) {} }",
    "`builder_name` must be set on individual `#[builder(...)]` methods, not on the `impl` block"
)]
#[case::impl_level_state_mod_rejected(
    r#"state_mod = "shared""#,
    "impl Foo { #[builder] pub fn a(&self) {} }",
    "`state_mod` must be set on individual `#[builder(...)]` methods, not on the `impl` block"
)]
#[case::impl_level_start_fn_rejected(
    r#"start_fn = "shared""#,
    "impl Foo { #[builder] pub fn a(&self) {} }",
    "`start_fn` must be set on individual `#[builder(...)]` methods, not on the `impl` block"
)]
#[case::direct_field_rejected_on_fn(
    "",
    "fn bad(#[bok(field)] envs: Vec<String>) { let _ = envs; }",
    "`#[bok(field)]` is only supported on `#[derive(Builder)]` structs"
)]
fn rejects_invalid_fn_builder_inputs_with_clear_diagnostics(
    #[case] attr: &str,
    #[case] item: &str,
    #[case] expected: &str,
) {
    assert_eq!(attr_error(attr, item), expected);
}

#[rstest]
#[case::into_and_bool_param(
    r#"into, bool_param, prefix = "set_", vis = pub(crate)"#,
    "fn f(a: u32, b: bool) -> (u32, bool) { (a, b) }"
)]
#[case::flag_and_no_prefix(
    "flag, no_prefix",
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
fn expands_additional_fn_options_and_nested_type_rewrites(
    #[context] ctx: Context,
    #[case] attr: &str,
    #[case] item: &str,
) {
    let rendered = render_attr(attr, item);
    case_settings(&ctx).bind(|| assert_snapshot!(rendered));
}
