mod errors;

use std::collections::BTreeMap;

use indoc::indoc;
use insta::assert_snapshot;
use proc_macro2::TokenStream;
use syn::{DeriveInput, File, parse2};

use super::expand_from_sources;
use super::node::SourceFormat;
use crate::config::CrateConfig;

pub(super) fn render_inline_many(source: &str, sources: &[(&str, &str, SourceFormat)]) -> String {
    let tokens: TokenStream = source.parse().expect("valid Rust test struct");
    let parsed: DeriveInput = parse2(tokens).expect("DeriveInput parses");
    let config = CrateConfig::default();
    let map: BTreeMap<&str, (&str, SourceFormat)> = sources
        .iter()
        .map(|&(file_rel, content, format)| (file_rel, (content, format)))
        .collect();
    let expanded = expand_from_sources(&parsed, &config, &map).expect("macro expansion succeeds");
    let file: File = parse2(expanded).expect("expanded tokens parse as a Rust file");
    prettyplease::unparse(&file)
}

pub(super) fn render_inline(
    source: &str,
    file_rel: &str,
    content: &str,
    format: SourceFormat,
) -> String {
    render_inline_many(source, &[(file_rel, content, format)])
}

pub(super) fn inline_error(
    source: &str,
    file_rel: &str,
    content: &str,
    format: SourceFormat,
) -> String {
    let tokens: TokenStream = source.parse().expect("valid Rust test struct");
    let parsed: DeriveInput = parse2(tokens).expect("DeriveInput parses");
    let config = CrateConfig::default();
    let map = BTreeMap::from([(file_rel, (content, format))]);
    expand_from_sources(&parsed, &config, &map)
        .expect_err("invalid input must fail expansion")
        .to_string()
}

#[cfg(feature = "defaults-toml")]
#[test]
fn expands_toml_const_defaults_with_prefix_and_duration() {
    let toml = indoc! {r#"
        [service]
        name = "bok-api"
        port = 8080
        enabled = true
        timeout = "15s"
        max_conns = 64
        allowed_hosts = ["localhost", "127.0.0.1"]
        ports = [80, 443]
    "#};
    let output = render_inline(
        indoc! {r#"
            #[derive(Defaults)]
            #[bok(file = "defaults.toml", section = "service", const)]
            pub struct ServiceDefaults {
                pub name: &'static str,
                pub port: u16,
                pub enabled: bool,
                pub timeout: Duration,
                pub max_conns: NonZeroU16,
                pub allowed_hosts: &'static [&'static str],
                pub ports: [u16; 2],
                pub optional_tag: Option<&'static str>,
            }
        "#},
        "defaults.toml",
        toml,
        SourceFormat::Toml,
    );
    assert_snapshot!("defaults_toml_const_prefix", output);
}

#[cfg(feature = "defaults-yaml")]
#[test]
fn expands_yaml_runtime_defaults_with_nested_keys_maps_and_map_closure() {
    let yaml = indoc! {r#"
        http:
          host: "api.example.com"
          timeouts:
            connect: "250ms"
          retries: 3
          tags:
            - fast
            - typed
          headers:
            accept: application/json
          tls:
            enabled: true
          note: null
    "#};
    let output = render_inline(
        indoc! {r#"
            #[derive(Defaults)]
            #[bok(file = "defaults.yaml", section = "http")]
            pub struct HttpDefaults {
                pub host: String,
                #[bok(key = "timeouts.connect")]
                pub connect_timeout: Duration,
                #[bok(map = |raw: u8| RetryCount(raw))]
                pub retries: RetryCount,
                pub tags: Vec<String>,
                pub headers: BTreeMap<String, String>,
                #[bok(nested)]
                pub tls: TlsDefaults,
                pub note: Option<String>,
                #[bok(default = 42_usize)]
                pub fallback_limit: usize,
                #[bok(defaults(skip))]
                pub runtime_id: usize,
            }
        "#},
        "defaults.yaml",
        yaml,
        SourceFormat::Yaml,
    );
    assert_snapshot!("defaults_yaml_runtime_nested", output);
}

#[cfg(feature = "defaults-toml")]
#[test]
fn expands_integer_and_float_types() {
    let toml = indoc! {"
        u_8 = 1
        u_16 = 2
        u_32 = 3
        u_64 = 4
        u_128 = 5
        u_size = 6
        i_8 = -1
        i_16 = -2
        i_32 = -3
        i_64 = -4
        i_128 = -5
        i_size = -6
        ratio_32 = 1.5
        ratio_64 = 2
    "};
    let rendered = render_inline(
        indoc! {r#"
            #[bok(file = "nums.toml")]
            pub struct NumDefaults {
                pub u_8: u8,
                pub u_16: u16,
                pub u_32: u32,
                pub u_64: u64,
                pub u_128: u128,
                pub u_size: usize,
                pub i_8: i8,
                pub i_16: i16,
                pub i_32: i32,
                pub i_64: i64,
                pub i_128: i128,
                pub i_size: isize,
                pub ratio_32: f32,
                pub ratio_64: f64,
            }
        "#},
        "nums.toml",
        toml,
        SourceFormat::Toml,
    );
    assert_snapshot!("defaults_toml_numbers", rendered);
}

#[cfg(feature = "defaults-toml")]
#[test]
fn expands_durations_paths_sets_and_custom_names() {
    let toml = indoc! {r#"
        sep = ","
        d_ns = "10ns"
        d_us = "20us"
        d_ms = "30ms"
        d_m = "2m"
        d_h = "1h"
        label = "demo"
        path = "/tmp/demo"
        set = ["a", "b"]
        opt_some = 7
        when = 2026-12-26T00:00:00Z
        type = "kind"
        extra = { nested_key = 1 }
    "#};
    let rendered = render_inline(
        indoc! {r#"
            #[bok(defaults(file = "all.toml", format = "toml", const_name = "PRESET", fn_name = "preset", no_default, allow_unknown, vis = pub(crate)), with(prefix = "set_"), into)]
            pub struct AllExtras {
                pub sep: char,
                pub d_ns: Duration, pub d_us: Duration, pub d_ms: Duration,
                pub d_m: Duration, pub d_h: Duration,
                pub label: Cow<'static, str>,
                pub path: PathBuf,
                pub set: BTreeSet<String>,
                pub opt_some: Option<u8>,
                pub when: String,
                pub r#type: String,
                #[bok(defaults(default), with(into))]
                pub omitted_default: usize,
            }
        "#},
        "all.toml",
        toml,
        SourceFormat::Toml,
    );
    assert_snapshot!("defaults_toml_extras", rendered);
}

#[cfg(feature = "defaults-toml")]
#[test]
fn expands_const_nested_and_explicit_const_fallback() {
    let toml = indoc! {"
        [child]
        enabled = true
    "};
    let rendered = render_inline(
        indoc! {r#"
            #[bok(file = "nested.toml", const)]
            pub struct Parent {
                #[bok(nested)]
                pub child: Child,
                #[bok(defaults(skip), default = 9_u8)]
                pub skipped: u8,
            }
        "#},
        "nested.toml",
        toml,
        SourceFormat::Toml,
    );
    assert_snapshot!("defaults_toml_const_nested", rendered);
}

#[cfg(feature = "defaults-toml")]
#[test]
fn expands_inline_structs_slices_maps_box_and_vec_deque() {
    let toml = indoc! {r#"
        ttl = 300
        fallback = "1.1.1.1"
        queue = ["primary", "secondary"]
        [upstream]
        host = "dns.example.com"
        port = 853
        [[overrides]]
        mask = "*.internal"
        ip = "192.0.2.53"
        [routes.api]
        host = "api.internal"
        port = 8443
    "#};
    let const_rendered = render_inline(
        indoc! {r#"
            #[deprecated(since = "0.0.1", note = "use NextDns")]
            #[bok(file = "dns.toml", const, allow_unknown)]
            pub struct ConstDns {
                pub ttl: u16,
                #[bok(inline)]
                pub upstream: Upstream<'static>,
                #[bok(inline)]
                pub overrides: &'static [Override],
            }
        "#},
        "dns.toml",
        toml,
        SourceFormat::Toml,
    );
    assert_snapshot!("defaults_toml_const_inline", const_rendered);

    let runtime_rendered = render_inline(
        indoc! {r#"
            #[bok(file = "dns.toml")]
            pub struct RuntimeDns {
                pub ttl: u16,
                pub fallback: Box<str>,
                pub queue: VecDeque<String>,
                #[bok(inline(default))]
                pub upstream: Upstream<'static>,
                #[bok(inline)]
                pub overrides: Vec<Override>,
                #[bok(inline)]
                pub routes: BTreeMap<String, Route>,
                #[bok(inline(default))]
                pub optional_route: Option<Route>,
            }
        "#},
        "dns.toml",
        toml,
        SourceFormat::Toml,
    );
    assert_snapshot!("defaults_toml_runtime_inline", runtime_rendered);
}

#[cfg(feature = "defaults-toml")]
#[test]
fn expands_multi_preset_defaults_same_file_and_multi_file() {
    let glyphs_toml = indoc! {r#"
        [unicode]
        pointer = "›"
        mask = "•"

        [ascii]
        pointer = ">"
        mask = "*"
    "#};
    let rendered = render_inline(
        indoc! {r#"
            #[derive(Defaults)]
            #[bok(defaults(
                file = "glyphs.toml",
                preset(section = "unicode", default),
                preset(section = "ascii"),
            ))]
            pub struct PromptGlyphs {
                pub pointer: String,
                pub mask: char,
            }
        "#},
        "glyphs.toml",
        glyphs_toml,
        SourceFormat::Toml,
    );
    assert_snapshot!("defaults_multi_preset_runtime", rendered);

    let const_multi = render_inline_many(
        indoc! {r#"
            #[derive(Defaults)]
            #[bok(defaults(
                const,
                preset(file = "fast.toml", fn_name = "fast", default),
                preset(file = "safe.toml", fn_name = "safe", vis = pub(crate)),
            ))]
            pub struct Limits {
                pub retries: u8,
                pub timeout: Duration,
            }
        "#},
        &[
            (
                "fast.toml",
                indoc! {r#"
                    retries = 1
                    timeout = "500ms"
                "#},
                SourceFormat::Toml,
            ),
            (
                "safe.toml",
                indoc! {r#"
                    retries = 5
                    timeout = "5s"
                "#},
                SourceFormat::Toml,
            ),
        ],
    );
    assert_snapshot!("defaults_multi_preset_const_files", const_multi);
}
