use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;

use bok::With;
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
    #[bok(iter)]
    ports: Vec<u16>,
    #[bok(iter_into)]
    tags: BTreeSet<String>,
    #[bok(iter_into)]
    headers: BTreeMap<String, String>,
    #[bok(skip)]
    skipped: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, With)]
struct AppConfig {
    #[bok(nested)]
    http: HttpConfig,
    #[bok(nested)]
    tls: Option<TlsConfig>,
    #[bok(with = |secs: u64| -> Duration {
        if secs == 0 {
            return Duration::from_secs(1);
        }
        Duration::from_secs(secs)
    })]
    shutdown_grace: Duration,
    #[bok(with = |(host, port): (&str, u16)| format!("{host}:{port}"))]
    endpoint: String,
    r#type: String,
    #[bok(rename = "env_name")]
    environment: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, With)]
#[bok(no_prefix, into)]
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
#[bok(prefix = "set_", exact)]
struct ExactPrefixedConfig {
    name: String,
    #[bok(into)]
    alias: String,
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
fn supports_custom_prefix_struct_exact_and_field_into_override() {
    let cfg = ExactPrefixedConfig::default()
        .set_name(String::from("primary"))
        .set_alias("secondary");

    assert_eq!(cfg.name, "primary");
    assert_eq!(cfg.alias, "secondary");
}

#[test]
fn supports_explicit_bool_param_opt_in() {
    use bool_param_opt_in::Flags;

    let enabled = Flags::default().with_keep_alive(true);
    assert!(enabled.keep_alive);
    let disabled = enabled.with_keep_alive(false);
    assert!(!disabled.keep_alive);
}
