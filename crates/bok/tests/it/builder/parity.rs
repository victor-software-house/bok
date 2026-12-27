use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::num::ParseIntError;

use bok::Builder;
use insta::assert_snapshot;

#[derive(Clone, Debug, PartialEq, Eq, Builder)]
#[bok(
    derive(Clone, Debug, PartialEq, Eq),
    on(String, into),
    on(Vec<_>, iter, into),
    builder(getter)
)]
struct Request {
    #[bok(start_fn)]
    method: String,
    #[bok(start_fn)]
    url: String,
    #[bok(required)]
    trace_id: Option<String>,
    #[bok(required)]
    confirm: bool,
    #[bok(builder(getter = "read_timeout"))]
    timeout_ms: u32,
    #[bok(builder(no_getter))]
    secret: String,
    #[bok(each = "add_tag")]
    tags: Vec<String>,
    #[bok(each(name = "header", into))]
    headers: BTreeMap<String, String>,
    dry_run: bool,
    #[cfg(any())]
    disabled_field: String,
    #[cfg(feature = "builder")]
    #[bok(default = 1_u8)]
    version: u8,
}

#[test]
fn supports_start_fn_required_on_rules_getters_derives_and_accumulators() {
    let base = Request::builder("POST", "https://api.example.com")
        .trace_id(Some(String::from("tr-1")))
        .confirm()
        .timeout_ms(2500)
        .secret("tok")
        .add_tag("v1")
        .add_tag("prod")
        .header("x-env", "live");

    assert_eq!(base.get_method(), "POST");
    assert_eq!(base.get_url(), "https://api.example.com");
    assert_eq!(base.read_timeout(), 2500);
    assert_eq!(base.get_version(), None);
    assert_eq!(base.get_tags(), &["v1", "prod"]);

    let cloned = base.clone();
    assert_eq!(base, cloned);
    assert_snapshot!("builder_value_debug_output", format!("{base:?}"));

    let req = base.dry_run().build();
    assert_eq!(req.method, "POST");
    assert_eq!(req.trace_id.as_deref(), Some("tr-1"));
    assert!(req.confirm);
    assert!(req.dry_run);
    assert_eq!(req.version, 1);
    assert_eq!(req.tags, vec!["v1", "prod"]);

    let alt = cloned.without_dry_run().version(2).build();
    assert!(!alt.dry_run);
    assert_eq!(alt.version, 2);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Builder)]
#[bok(const, builder(getter))]
struct ConstEndpoint {
    #[bok(start_fn)]
    host: &'static str,
    port: u16,
    tls: bool,
    #[bok(default = 3_u8)]
    retries: u8,
    label: Option<&'static str>,
}

const CONST_ENDPOINT: ConstEndpoint = {
    let builder = ConstEndpoint::builder("const.example.com")
        .port(8443)
        .tls()
        .label("edge");
    assert!(builder.get_port() == 8443, "const getter reads set port");
    builder.build()
};

const CONST_REBUILT: ConstEndpoint = CONST_ENDPOINT.to_builder().port(9443).without_tls().build();

#[test]
fn evaluates_const_builder_and_to_builder_at_compile_time() {
    const {
        assert!(CONST_ENDPOINT.tls, "const builder enables tls");
        assert!(!CONST_REBUILT.tls, "to_builder clears tls");
    }
    assert_eq!(CONST_ENDPOINT.host, "const.example.com");
    assert_eq!(CONST_ENDPOINT.port, 8443);
    assert_eq!(CONST_ENDPOINT.retries, 3);
    assert_eq!(CONST_ENDPOINT.label, Some("edge"));
    assert_eq!(CONST_REBUILT.port, 9443);
}

#[derive(Clone, Debug, PartialEq, Eq, Builder)]
#[bok(default)]
struct DefaultedConfig {
    #[bok(default = 8080_u16)]
    port: u16,
    verbose: bool,
    tag: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Builder)]
#[bok(on(_, default))]
struct AllOptionalViaOn {
    host: String,
    port: u16,
    retries: u8,
}

#[test]
fn generates_default_impl_and_on_wildcard_default_fields() {
    let def = DefaultedConfig::default();
    assert_eq!(def.port, 8080);
    assert!(!def.verbose);
    assert_eq!(def.tag, None);

    let toggled = DefaultedConfig::builder().verbose().build();
    assert!(toggled.verbose);
    let untoggled = DefaultedConfig::builder().without_verbose().build();
    assert!(!untoggled.verbose);

    let all_opt = AllOptionalViaOn::builder().port(9000).build();
    assert_eq!(all_opt.host, "");
    assert_eq!(all_opt.port, 9000);
    assert_eq!(all_opt.retries, 0);
}

#[derive(Clone, Debug, PartialEq, Eq, Builder)]
struct ConversionCases {
    #[bok(iter, exact)]
    ports: Vec<u16>,
    #[bok(into)]
    label: String,
    #[bok(try_into)]
    small: u8,
    #[bok(from_str)]
    parsed_port: u16,
    #[bok(clone)]
    cloned: String,
    #[bok(map = |raw: &str| -> Result<u16, ParseIntError> { raw.parse() })]
    checked: Option<u16>,
    #[bok(map = |raw: &str| -> Result<u16, ParseIntError> { raw.parse() })]
    stored_result: Result<u16, ParseIntError>,
    #[bok(each(name = "push_q", into))]
    queue: VecDeque<u16>,
    #[bok(each(name = "add_set", exact))]
    seen: BTreeSet<String>,
}

#[test]
fn supports_d1_conversions_fallible_map_and_unified_each_accumulators() {
    let shared = String::from("shared");
    let built = ConversionCases::builder()
        .ports([10_u16, 20])
        .label("ok")
        .small(7_u16)
        .expect("7 fits in u8")
        .parsed_port("443")
        .expect("valid port")
        .cloned(&shared)
        .checked("9090")
        .expect("valid checked port")
        .stored_result("1234")
        .push_q(1_u8)
        .push_q(2_u16)
        .add_set(String::from("a"))
        .add_set(String::from("b"))
        .build();

    assert_eq!(built.ports, vec![10, 20]);
    assert_eq!(built.label, "ok");
    assert_eq!(built.small, 7);
    assert_eq!(built.parsed_port, 443);
    assert_eq!(built.cloned, "shared");
    assert_eq!(built.checked, Some(9090));
    assert_eq!(built.stored_result, Ok(1234));
    assert_eq!(built.queue, VecDeque::from([1, 2]));
    assert_eq!(
        built.seen,
        BTreeSet::from([String::from("a"), String::from("b")])
    );

    // Primary setter stays exact when `each` uses `into`.
    let exact_queue = ConversionCases::builder()
        .ports([])
        .label("ok")
        .small(1_u8)
        .expect("fits")
        .parsed_port("80")
        .expect("valid")
        .cloned(&shared)
        .stored_result("1")
        .queue(VecDeque::new())
        .seen(BTreeSet::new())
        .build();
    assert!(exact_queue.queue.is_empty());
    assert!(exact_queue.seen.is_empty());

    let overflow_err = ConversionCases::builder()
        .small(999_u16)
        .expect_err("999 overflows u8");
    assert_snapshot!(
        overflow_err.to_string(),
        @"number too large to fit in target type"
    );
    let parse_err = ConversionCases::builder()
        .parsed_port("not-a-port")
        .expect_err("invalid port string");
    assert_snapshot!(parse_err.to_string(), @"invalid digit found in string");
    let opt_err = ConversionCases::builder()
        .checked("bad")
        .expect_err("invalid checked port string");
    assert_snapshot!(opt_err.to_string(), @"invalid digit found in string");
}

#[cfg(feature = "getter")]
#[test]
fn supports_distinct_scoped_prefixes_across_getter_and_builder() {
    use bok::Getter;

    #[derive(Clone, Debug, PartialEq, Eq, Getter, Builder)]
    #[bok(
        getter(prefix = "get_"),
        builder(setter_prefix = "set_", getter_prefix = "read_", getter)
    )]
    struct DualPrefixed {
        port: u16,
        #[bok(builder(setter_prefix = "put_", getter(no_prefix)))]
        bare_tag: u8,
    }

    let pending = DualPrefixed::builder().set_port(8080).put_bare_tag(3);
    assert_eq!(pending.read_port(), 8080);
    assert_eq!(pending.bare_tag(), 3);
    let built = pending.build();
    assert_eq!(built.get_port(), 8080);
    assert_eq!(built.get_bare_tag(), 3);
}

#[deprecated(since = "0.0.1", note = "use Request instead")]
#[derive(Clone, Debug, PartialEq, Eq, Builder)]
#[bok(derive(Clone, Debug, PartialEq, Eq), default)]
struct DeprecatedBuilderTarget {
    #[bok(default = 1_u8)]
    level: u8,
}

#[test]
#[expect(deprecated, reason = "exercises Builder on a deprecated struct")]
fn compiles_cleanly_for_deprecated_builder_struct() {
    let val = DeprecatedBuilderTarget::builder().level(4).build();
    assert_eq!(val.level, 4);
    assert_eq!(DeprecatedBuilderTarget::default().level, 1);
}
