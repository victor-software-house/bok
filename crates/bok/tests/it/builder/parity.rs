use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::num::ParseIntError;

use bok::Builder;
use insta::assert_snapshot;

#[derive(Clone, Debug, PartialEq, Eq, Builder)]
#[bok(
    derive(Clone, Debug, PartialEq, Eq),
    on(String, into),
    on(Vec<_>, iter_into),
    getter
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
    #[bok(getter = "read_timeout")]
    timeout_ms: u32,
    #[bok(no_getter)]
    secret: String,
    #[bok(push_into = "add_tag")]
    tags: Vec<String>,
    #[bok(insert_into = "header")]
    headers: BTreeMap<String, String>,
    #[bok(no_bool_setter)]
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
#[bok(const, getter)]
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
        .set_tls(true)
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
#[bok(default_impl)]
struct DefaultedConfig {
    #[bok(default = 8080_u16)]
    port: u16,
    verbose: bool,
    tag: Option<String>,
}

#[test]
fn generates_default_impl_and_runtime_bool_setter() {
    let def = DefaultedConfig::default();
    assert_eq!(def.port, 8080);
    assert!(!def.verbose);
    assert_eq!(def.tag, None);

    let toggled = DefaultedConfig::builder().set_verbose(true).build();
    assert!(toggled.verbose);
    let untoggled = DefaultedConfig::builder().set_verbose(false).build();
    assert!(!untoggled.verbose);
}

#[derive(Clone, Debug, PartialEq, Eq, Builder)]
struct CustomWithCases {
    #[bok(with = FromIterator::from_iter)]
    ports: Vec<u16>,
    #[bok(with = From::from)]
    label: String,
    #[bok(with = TryFrom::try_from)]
    small: u8,
    #[bok(with = FromStr::from_str)]
    parsed_port: u16,
    #[bok(with = Clone::clone)]
    cloned: String,
    #[bok(with = |raw: &str| -> Result<u16, ParseIntError> { raw.parse() })]
    checked: Option<u16>,
    #[bok(with = |raw: &str| -> Result<u16, ParseIntError> { raw.parse() })]
    stored_result: Result<u16, ParseIntError>,
    #[bok(push = "push_q")]
    queue: VecDeque<u8>,
    #[bok(push_into = "add_set")]
    seen: BTreeSet<String>,
}

#[test]
fn supports_well_known_with_paths_fallible_with_and_collection_accumulators() {
    let shared = String::from("shared");
    let built = CustomWithCases::builder()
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
        .push_q(1)
        .push_q(2)
        .add_set("a")
        .add_set("b")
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

    let overflow_err = CustomWithCases::builder()
        .small(999_u16)
        .expect_err("999 overflows u8");
    assert_snapshot!(
        overflow_err.to_string(),
        @"number too large to fit in target type"
    );
    let parse_err = CustomWithCases::builder()
        .parsed_port("not-a-port")
        .expect_err("invalid port string");
    assert_snapshot!(parse_err.to_string(), @"invalid digit found in string");
    let opt_err = CustomWithCases::builder()
        .checked("bad")
        .expect_err("invalid checked port string");
    assert_snapshot!(opt_err.to_string(), @"invalid digit found in string");
}

#[cfg(feature = "getters")]
#[test]
fn allows_top_level_prefix_alongside_scoped_builder_prefix() {
    use bok::Getters;

    #[derive(Clone, Debug, PartialEq, Eq, Getters, Builder)]
    #[bok(prefix = "get_", builder(prefix = "set_"))]
    struct DualPrefixed {
        port: u16,
    }

    let built = DualPrefixed::builder().set_port(8080).build();
    assert_eq!(built.get_port(), 8080);
}

#[deprecated(since = "0.0.1", note = "use Request instead")]
#[derive(Clone, Debug, PartialEq, Eq, Builder)]
#[bok(derive(Clone, Debug, PartialEq, Eq), default_impl)]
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
