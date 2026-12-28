use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::num::ParseIntError;

use bok::Builder;
use insta::internals::SettingsBindDropGuard;
use insta::{assert_debug_snapshot, assert_snapshot};
use rstest::{Context, rstest};

use crate::common::{case_settings, it_snapshots};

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

#[rstest]
fn supports_start_fn_required_on_rules_getters_derives_and_accumulators(
    _it_snapshots: SettingsBindDropGuard,
) {
    let base = Request::builder("POST", "https://api.example.com")
        .trace_id(Some(String::from("tr-1")))
        .confirm()
        .timeout_ms(2500)
        .secret("tok")
        .add_tag("v1")
        .add_tag("prod")
        .header("x-env", "live");

    assert_eq!(
        (
            base.get_method(),
            base.get_url(),
            base.read_timeout(),
            base.get_version(),
            base.get_tags(),
        ),
        (
            "POST",
            "https://api.example.com",
            2500,
            None,
            &[String::from("v1"), String::from("prod")][..],
        )
    );

    let cloned = base.clone();
    assert_eq!(base, cloned);
    assert_snapshot!("builder_value_debug_output", format!("{base:?}"));

    let req = base.dry_run().build();
    let alt = cloned.without_dry_run().version(2).build();
    assert_debug_snapshot!((req, alt));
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

#[rstest]
fn evaluates_const_builder_and_to_builder_at_compile_time(_it_snapshots: SettingsBindDropGuard) {
    const {
        assert!(CONST_ENDPOINT.tls, "const builder enables tls");
        assert!(!CONST_REBUILT.tls, "to_builder clears tls");
    }
    assert_debug_snapshot!((CONST_ENDPOINT, CONST_REBUILT));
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

#[rstest]
fn generates_default_impl_and_on_wildcard_default_fields(_it_snapshots: SettingsBindDropGuard) {
    let def = DefaultedConfig::default();
    let toggled = DefaultedConfig::builder().verbose().build();
    let untoggled = DefaultedConfig::builder().without_verbose().build();
    let all_opt = AllOptionalViaOn::builder().port(9000).build();
    assert_debug_snapshot!((def, toggled, untoggled, all_opt));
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

#[rstest]
fn supports_d1_conversions_fallible_map_and_unified_each_accumulators(
    _it_snapshots: SettingsBindDropGuard,
) {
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

    assert_debug_snapshot!((built, exact_queue));
}

#[derive(Clone, Copy)]
enum ConversionFailure {
    SmallOverflow,
    InvalidPort,
    InvalidChecked,
}

#[rstest]
#[case::small_overflow(ConversionFailure::SmallOverflow)]
#[case::invalid_port(ConversionFailure::InvalidPort)]
#[case::invalid_checked(ConversionFailure::InvalidChecked)]
fn reports_fallible_conversion_errors(#[context] ctx: Context, #[case] failure: ConversionFailure) {
    let rendered = match failure {
        ConversionFailure::SmallOverflow => ConversionCases::builder()
            .small(999_u16)
            .expect_err("999 overflows u8")
            .to_string(),
        ConversionFailure::InvalidPort => ConversionCases::builder()
            .parsed_port("not-a-port")
            .expect_err("invalid port string")
            .to_string(),
        ConversionFailure::InvalidChecked => ConversionCases::builder()
            .checked("bad")
            .expect_err("invalid checked port string")
            .to_string(),
    };
    case_settings(&ctx).bind(|| assert_snapshot!(rendered));
}

#[cfg(feature = "getter")]
#[rstest]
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
    assert_eq!((pending.read_port(), pending.bare_tag()), (8080, 3));
    let built = pending.build();
    assert_eq!((built.get_port(), built.get_bare_tag()), (8080, 3));
}

#[deprecated(since = "0.0.1", note = "use Request instead")]
#[derive(Clone, Debug, PartialEq, Eq, Builder)]
#[bok(derive(Clone, Debug, PartialEq, Eq), default)]
struct DeprecatedBuilderTarget {
    #[bok(default = 1_u8)]
    level: u8,
}

#[rstest]
#[expect(deprecated, reason = "exercises Builder on a deprecated struct")]
fn compiles_cleanly_for_deprecated_builder_struct() {
    let val = DeprecatedBuilderTarget::builder().level(4).build();
    assert_eq!(
        (val.level, DeprecatedBuilderTarget::default().level),
        (4, 1)
    );
}
