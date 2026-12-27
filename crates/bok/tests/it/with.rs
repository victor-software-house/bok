use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;

use bok::With;
use insta::assert_snapshot;
use rstest::rstest;

#[derive(Clone, Debug, Default, PartialEq, Eq, With)]
struct TlsConfig {
    ca_bundle: Option<PathBuf>,
    allow_insecure: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, With)]
struct HttpConfig {
    /// Time to wait for a reply.
    timeout: Duration,
    allow_private_hosts: bool,
    user_agent: Option<String>,
    #[bok(exact)]
    host: String,
    #[bok(iter, exact)]
    ports: Vec<u16>,
    #[bok(iter)]
    tags: BTreeSet<String>,
    #[bok(iter)]
    headers: BTreeMap<String, String>,
    #[bok(with(skip))]
    skipped: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, With)]
struct AppConfig {
    #[bok(nested)]
    http: HttpConfig,
    #[bok(nested)]
    tls: Option<TlsConfig>,
    #[bok(map = |secs: u64| -> Duration {
        if secs == 0 {
            return Duration::from_secs(1);
        }
        Duration::from_secs(secs)
    })]
    shutdown_grace: Duration,
    #[bok(map = |(host, port): (&str, u16)| format!("{host}:{port}"))]
    endpoint: String,
    r#type: String,
    #[bok(with(rename = "env_name"))]
    environment: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, With)]
#[bok(with(no_prefix), into)]
struct BareConfig<'a, T>
where
    T: Clone + PartialEq,
{
    label: &'a str,
    retries: usize,
    payload: T,
    r#type: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, With)]
#[bok(with(prefix = "set_"), exact)]
struct ExactPrefixedConfig {
    name: String,
    #[bok(into)]
    alias: String,
    #[bok(with(no_prefix))]
    bare_tag: u8,
}

#[expect(
    clippy::fn_params_excessive_bools,
    reason = "explicitly tests the #[bok(bool_param)] opt-in setter"
)]
mod bool_param_opt_in {
    use bok::With;

    #[derive(Clone, Debug, Default, PartialEq, Eq, With)]
    #[bok(vis = pub(super))]
    pub(super) struct Flags {
        #[bok(bool_param)]
        pub(super) keep_alive: bool,
    }
}

#[test]
fn updates_flat_nested_option_flag_and_collection_fields() {
    let base = AppConfig::default().with_http(|http| {
        http.with_timeout(Duration::from_secs(10))
            .with_allow_private_hosts()
            .with_user_agent("bok/0.1")
            .with_host(String::from("example.com"))
            .with_ports([80, 443])
            .with_tags(["fast", "typed"])
            .with_headers([("x-client", "bok"), ("accept", "application/json")])
    });

    assert_eq!(base.http.timeout, Duration::from_secs(10));
    assert!(base.http.allow_private_hosts);
    assert_eq!(base.http.user_agent.as_deref(), Some("bok/0.1"));
    assert_eq!(base.http.host, "example.com");
    assert_eq!(base.http.ports, vec![80, 443]);
    assert_eq!(
        base.http.tags,
        BTreeSet::from([String::from("fast"), String::from("typed")])
    );
    assert_eq!(
        base.http.headers,
        BTreeMap::from([
            (String::from("accept"), String::from("application/json")),
            (String::from("x-client"), String::from("bok")),
        ])
    );
    assert_eq!(base.http.skipped, 0);

    let updated = base
        .clone()
        .with_http(|http| http.without_allow_private_hosts().without_user_agent())
        .with_tls(|tls| {
            tls.with_ca_bundle("/etc/ssl/cert.pem")
                .with_allow_insecure()
        })
        .with_shutdown_grace(30)
        .with_endpoint(("localhost", 8080))
        .with_type("service")
        .with_env_name("staging");

    assert_eq!(
        AppConfig::default().with_shutdown_grace(0).shutdown_grace,
        Duration::from_secs(1)
    );

    assert!(base.http.allow_private_hosts);
    assert!(!updated.http.allow_private_hosts);
    assert_eq!(updated.http.user_agent, None);
    assert_eq!(
        updated.tls,
        Some(TlsConfig {
            ca_bundle: Some(PathBuf::from("/etc/ssl/cert.pem")),
            allow_insecure: true,
        })
    );
    assert_eq!(updated.shutdown_grace, Duration::from_secs(30));
    assert_eq!(updated.endpoint, "localhost:8080");
    assert_eq!(updated.r#type, "service");
    assert_eq!(updated.environment, "staging");

    let cleared = updated.without_tls();
    assert_eq!(cleared.tls, None);
}

#[rstest]
#[case::some(Some("custom-agent"), Some("custom-agent"))]
#[case::none(None::<&str>, None)]
fn maybe_setter_updates_optional_field(
    #[case] input: Option<&str>,
    #[case] expected: Option<&str>,
) {
    let cfg = HttpConfig::default()
        .with_user_agent("initial")
        .maybe_user_agent(input);
    assert_eq!(cfg.user_agent.as_deref(), expected);
}

#[test]
fn supports_no_prefix_struct_into_lifetimes_generics_and_raw_keywords() {
    let cfg = BareConfig {
        label: "initial",
        retries: 0,
        payload: String::new(),
        r#type: String::new(),
    }
    .label("updated")
    .retries(3_u8)
    .payload("owned")
    .r#type("worker");

    assert_eq!(cfg.label, "updated");
    assert_eq!(cfg.retries, 3);
    assert_eq!(cfg.payload, "owned");
    assert_eq!(cfg.r#type, "worker");
}

#[test]
fn supports_custom_prefix_struct_exact_and_field_overrides() {
    let cfg = ExactPrefixedConfig::default()
        .set_name(String::from("primary"))
        .set_alias("secondary")
        .bare_tag(7);

    assert_eq!(cfg.name, "primary");
    assert_eq!(cfg.alias, "secondary");
    assert_eq!(cfg.bare_tag, 7);
}

#[test]
fn supports_explicit_bool_param_opt_in() {
    use bool_param_opt_in::Flags;

    let enabled = Flags::default().with_keep_alive(true);
    assert!(enabled.keep_alive);
    let disabled = enabled.with_keep_alive(false);
    assert!(!disabled.keep_alive);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, With)]
#[bok(const)]
struct ConstWithConfig {
    port: u16,
    tls: bool,
    tag: Option<&'static str>,
}

const CONST_WITH: ConstWithConfig = ConstWithConfig {
    port: 80,
    tls: false,
    tag: None,
}
.with_port(443)
.with_tls()
.with_tag("edge");

#[derive(Clone, Debug, Default, PartialEq, Eq, With)]
struct NestedChild {
    host: String,
    port: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct NonDefaultTag(&'static str);

#[derive(Clone, Debug, Default, PartialEq, Eq, With)]
#[bok(nested)]
struct StructNestedParent {
    primary: NestedChild,
    #[bok(nested)]
    backup: Option<NestedChild>,
    non_default: Option<NonDefaultTag>,
    #[bok(no_nested)]
    label: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, With)]
#[bok(on(String, exact))]
struct ErgonomicWith {
    exact_name: String,
    #[bok(each = "add_tag")]
    tags: Vec<String>,
    #[bok(each(name = "header", into))]
    headers: BTreeMap<String, String>,
    #[bok(each(name = "push_port", into))]
    ports: Vec<u16>,
    #[bok(from_str)]
    port: u16,
    #[bok(try_into)]
    small: u8,
    #[bok(clone)]
    cloned: String,
    quiet: bool,
    #[cfg(any())]
    disabled: String,
}

#[deprecated(since = "0.0.1", note = "use ErgonomicWith instead")]
#[derive(Clone, Debug, Default, PartialEq, Eq, With)]
struct DeprecatedWithTarget {
    active: bool,
}

#[test]
fn supports_const_struct_nested_accumulators_conversions_and_deprecated() {
    const {
        assert!(CONST_WITH.tls, "const With enables tls");
    }
    assert_eq!(CONST_WITH.port, 443);
    assert_eq!(CONST_WITH.tag, Some("edge"));

    let parent = StructNestedParent::default()
        .with_primary(|child| child.with_host("a.example.com").with_port(443))
        .with_backup(|child| child.with_host("b.example.com"))
        .with_non_default(NonDefaultTag("canary"))
        .with_label("cluster");
    assert_eq!(parent.primary.host, "a.example.com");
    assert_eq!(parent.primary.port, 443);
    assert_eq!(
        parent.backup.as_ref().map(|c| c.host.as_str()),
        Some("b.example.com")
    );
    assert_eq!(parent.non_default, Some(NonDefaultTag("canary")));
    assert_eq!(parent.label, "cluster");

    let shared = String::from("shared");
    let cfg = ErgonomicWith::default()
        .with_exact_name(String::from("exact"))
        .add_tag("fast")
        .add_tag("typed")
        .header("accept", "json")
        .push_port(80_u8)
        .with_ports(Vec::new())
        .push_port(443_u16)
        .with_port("8080")
        .expect("valid port")
        .with_small(7_u16)
        .expect("7 fits in u8")
        .with_cloned(&shared)
        .with_quiet();
    assert_eq!(cfg.exact_name, "exact");
    assert_eq!(cfg.tags, vec!["fast", "typed"]);
    assert_eq!(cfg.headers.get("accept").map(String::as_str), Some("json"));
    assert_eq!(cfg.ports, vec![443]);
    assert_eq!(cfg.port, 8080);
    assert_eq!(cfg.small, 7);
    assert_eq!(cfg.cloned, "shared");
    assert!(cfg.quiet);
    assert!(!cfg.without_quiet().quiet);

    let bad_port_err = ErgonomicWith::default()
        .with_port("bad")
        .expect_err("invalid port");
    assert_snapshot!(bad_port_err.to_string(), @"invalid digit found in string");
}

#[test]
#[expect(deprecated, reason = "exercises With on a deprecated struct")]
fn compiles_cleanly_for_deprecated_with_struct() {
    let val = DeprecatedWithTarget::default().with_active();
    assert!(val.active);
}

#[test]
fn supports_per_field_const_and_field_selection() {
    #[derive(Clone, Debug, Default, PartialEq, Eq, With)]
    #[bok(with(no_prefix))]
    struct MixedConst {
        label: String,
        #[bok(with(const))]
        mask: char,
    }

    #[derive(Clone, Debug, Default, PartialEq, Eq, With)]
    #[bok(with(only(port)))]
    struct SelectedWith {
        host: String,
        port: u16,
    }

    const fn set_mask_const(mut cfg: MixedConst) -> MixedConst {
        cfg = cfg.mask('*');
        cfg
    }

    let updated = set_mask_const(MixedConst::default().label("prompt"));
    assert_eq!(updated.label, "prompt");
    assert_eq!(updated.mask, '*');

    let sel = SelectedWith {
        host: String::from("fixed"),
        port: 80,
    }
    .with_port(443);
    assert_eq!(sel.host, "fixed");
    assert_eq!(sel.port, 443);
}
