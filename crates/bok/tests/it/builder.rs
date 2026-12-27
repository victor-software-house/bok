use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;

use bok::Builder;
use insta::assert_snapshot;
use rstest::rstest;

struct NonDebugToken(u32);

#[derive(Clone, Debug, Default, PartialEq, Eq, bok::With)]
struct TlsConfig {
    allow_insecure: bool,
    min_version: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Builder)]
struct ClientConfig {
    /// Target host.
    host: String,
    port: u16,
    allow_private_hosts: bool,
    user_agent: Option<String>,
    ca_bundle: PathBuf,
    #[bok(default = 3_u8)]
    retries: u8,
    #[bok(nested, default)]
    tls: TlsConfig,
    #[bok(nested)]
    backup_tls: Option<TlsConfig>,
    #[bok(iter, default)]
    headers: BTreeMap<String, String>,
    #[bok(iter, exact, default)]
    tags: BTreeSet<u16>,
    #[bok(map = |secs: u64| Duration::from_secs(secs), default = Duration::from_secs(5))]
    timeout: Duration,
    #[bok(builder(skip), default = 77_usize)]
    internal_id: usize,
}

#[derive(Builder)]
struct HandleHolder {
    name: String,
    token: NonDebugToken,
}

#[derive(Clone, Debug, PartialEq, Eq, Builder)]
#[bok(overwritable, exact, bool_param)]
struct GenericFrame<'a, T: Clone + Send, const N: usize>
where
    [T; N]: Default,
{
    label: &'a str,
    #[bok(into)]
    tag: String,
    active: bool,
    #[bok(default)]
    fixed: [T; N],
}

#[derive(Clone, Debug, PartialEq, Eq, Builder)]
#[bok(
    builder_name = "CustomMaker",
    state_mod = "custom_state",
    start_fn = "start",
    finish_fn = "finish",
    no_to_builder
)]
struct CustomNamed {
    #[bok(builder(rename = "kind"))]
    r#type: String,
}

#[test]
fn builds_struct_and_round_trips_through_to_builder() {
    let base = ClientConfig::builder()
        .host("api.example.com")
        .port(443)
        .ca_bundle("/etc/ssl/cert.pem")
        .allow_private_hosts()
        .user_agent("bok/0.1")
        .tls(|tls| tls.with_min_version("1.3"))
        .backup_tls(TlsConfig::with_allow_insecure)
        .headers([("accept", "application/json")])
        .tags([80_u16, 443_u16])
        .timeout(15)
        .build();

    assert_eq!(base.host, "api.example.com");
    assert_eq!(base.port, 443);
    assert!(base.allow_private_hosts);
    assert_eq!(base.user_agent.as_deref(), Some("bok/0.1"));
    assert_eq!(base.ca_bundle, PathBuf::from("/etc/ssl/cert.pem"));
    assert_eq!(base.retries, 3);
    assert_eq!(base.tls.min_version, "1.3");
    assert!(
        base.backup_tls
            .as_ref()
            .is_some_and(|tls| tls.allow_insecure)
    );
    assert_eq!(base.timeout, Duration::from_secs(15));
    assert_eq!(base.internal_id, 77);

    let unchanged = base.clone().to_builder().build();
    assert_eq!(unchanged, base);

    let updated = base
        .to_builder()
        .host("staging.example.com")
        .without_allow_private_hosts()
        .without_user_agent()
        .tls(TlsConfig::with_allow_insecure)
        .without_backup_tls()
        .retries(9)
        .build();

    assert_eq!(updated.host, "staging.example.com");
    assert_eq!(updated.port, 443);
    assert!(!updated.allow_private_hosts);
    assert_eq!(updated.user_agent, None);
    assert!(updated.tls.allow_insecure);
    assert_eq!(updated.tls.min_version, "1.3");
    assert_eq!(updated.backup_tls, None);
    assert_eq!(updated.retries, 9);
    assert_eq!(updated.internal_id, 77);
}

#[rstest]
#[case::some(Some("custom-agent"), Some("custom-agent"))]
#[case::none(None, None)]
fn supports_maybe_setter_on_builder_and_to_builder(
    #[case] next_agent: Option<&str>,
    #[case] expected: Option<&str>,
) {
    let built = ClientConfig::builder()
        .host("a")
        .port(80)
        .ca_bundle("/tmp/ca")
        .maybe_user_agent(next_agent)
        .build();
    assert_eq!(built.user_agent.as_deref(), expected);

    let rebuilt = built.to_builder().maybe_user_agent(next_agent).build();
    assert_eq!(rebuilt.user_agent.as_deref(), expected);
}

#[test]
fn formats_debug_without_requiring_field_debug_bounds() {
    let partial = HandleHolder::builder().name("session");
    assert_snapshot!(
        format!("{partial:?}"),
        @"HandleHolderBuilder { name: <set>, token: <unset> }"
    );

    let holder = partial.token(NonDebugToken(9)).build();
    assert_eq!(holder.name, "session");
    assert_eq!(holder.token.0, 9);

    let preset = holder.to_builder();
    assert_snapshot!(
        format!("{preset:?}"),
        @"HandleHolderBuilder { name: <preset>, token: <preset> }"
    );
}

#[test]
fn supports_generics_lifetimes_const_params_overwritable_and_custom_names() {
    let frame = GenericFrame::<u8, 2>::builder()
        .label("first")
        .label("second")
        .tag("ok")
        .active(true)
        .active(false)
        .build();

    assert_eq!(frame.label, "second");
    assert_eq!(frame.tag, "ok");
    assert!(!frame.active);
    assert_eq!(frame.fixed, [0, 0]);

    let custom: CustomNamed = CustomNamed::start().kind("http").finish();
    assert_eq!(custom.r#type, "http");
}

#[cfg(all(feature = "defaults-toml", feature = "with", feature = "getter"))]
#[test]
fn composes_defaults_with_getter_and_builder_on_one_struct() {
    use core::num::NonZeroU16;

    use bok::{Defaults, Getter, With};

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Defaults, With, Getter, Builder)]
    #[bok(
        file = "tests/fixtures/defaults.toml",
        section = "service",
        const,
        allow_unknown,
        with(prefix = "set_")
    )]
    struct AllFour {
        name: &'static str,
        port: u16,
        enabled: bool,
        timeout: Duration,
        max_conns: NonZeroU16,
        delimiter: char,
        allowed_hosts: &'static [&'static str],
        ports: [u16; 2],
        optional_tag: Option<&'static str>,
    }

    let from_defaults = AllFour::default().set_port(8443);
    let rebuilt = from_defaults
        .to_builder()
        .port(9443)
        .optional_tag("canary")
        .build();

    assert_eq!(rebuilt.name(), "bok-service");
    assert_eq!(rebuilt.port(), 9443);
    assert!(rebuilt.enabled());
    assert_eq!(rebuilt.optional_tag(), Some("canary"));
}

#[test]
fn handles_generic_param_s_state_field_and_custom_prefix() {
    #[derive(Debug, PartialEq, Eq, Builder)]
    #[bok(builder(setter_prefix = "set_"))]
    struct Cache<S> {
        store: S,
        #[bok(builder(rename = "state"))]
        _state: u8,
    }

    #[derive(Debug, PartialEq, Eq, Builder)]
    struct S {
        count: u8,
    }

    #[derive(Debug, PartialEq, Eq, Builder)]
    struct WrapS {
        inner: S,
    }

    let cache = Cache::builder().set_store("mem").set_state(7).build();
    let Cache {
        store,
        _state: initial_state,
    } = cache;
    assert_eq!(store, "mem");
    assert_eq!(initial_state, 7);

    let updated = Cache {
        store: "mem",
        _state: 7,
    }
    .to_builder()
    .set_state(9)
    .build();
    let Cache {
        store: _,
        _state: next_state,
    } = updated;
    assert_eq!(next_state, 9);

    let concrete_s = S::builder().count(11).build();
    assert_eq!(concrete_s.count, 11);

    let wrapped_s = WrapS::builder().inner(concrete_s).build();
    assert_eq!(wrapped_s.inner.count, 11);
}

#[cfg(feature = "with")]
#[test]
fn scoped_with_prefix_does_not_rename_builder_setters() {
    use bok::With;

    #[derive(Clone, Debug, Default, PartialEq, Eq, With, Builder)]
    #[bok(with(prefix = "set_"))]
    struct Dual {
        host: String,
        port: u16,
    }

    let built = Dual::builder().host("api.example.com").port(443).build();
    let updated = built.set_port(8443);
    assert_eq!(updated.host, "api.example.com");
    assert_eq!(updated.port, 8443);
}

#[test]
fn avoids_storage_field_collisions_for_similar_snake_case_names() {
    #[derive(Debug, PartialEq, Eq, Builder)]
    struct Pairs {
        a_b: u8,
        ab: u8,
    }

    let pairs = Pairs::builder().a_b(1).ab(2).build();
    assert_eq!(pairs.a_b, 1);
    assert_eq!(pairs.ab, 2);
}

#[test]
fn supports_direct_builder_fields_with_custom_helpers_and_to_builder() {
    type Transform = Box<dyn Fn(&str) -> String>;

    #[derive(Builder)]
    struct Pipeline {
        #[bok(field)]
        envs: Vec<(String, String)>,
        #[bok(field = vec![String::from("default-tag")])]
        tags: Vec<String>,
        #[bok(field)]
        transforms: Vec<Transform>,
        target: String,
    }

    impl<S: pipeline_builder::State> PipelineBuilder<S> {
        fn env(mut self, key: impl Into<String>, val: impl Into<String>) -> Self {
            self.envs.push((key.into(), val.into()));
            self
        }

        fn tag(mut self, tag: impl Into<String>) -> Self {
            self.tags.push(tag.into());
            self
        }

        fn transform(mut self, f: impl Fn(&str) -> String + 'static) -> Self {
            self.transforms.push(Box::new(f));
            self
        }
    }

    let partial = Pipeline::builder()
        .env("RUST_LOG", "debug")
        .tag("canary")
        .transform(str::to_uppercase);
    assert_snapshot!(
        format!("{partial:?}"),
        @"PipelineBuilder { envs: <field>, tags: <field>, transforms: <field>, target: <unset> }"
    );

    let built = partial.target("api").build();
    assert_eq!(built.target, "api");
    assert_eq!(
        built.envs,
        vec![(String::from("RUST_LOG"), String::from("debug"))]
    );
    assert_eq!(built.tags, vec!["default-tag", "canary"]);
    assert_eq!(built.transforms.len(), 1);
    assert_eq!((built.transforms[0])("ok"), "OK");

    let rebuilt = built
        .to_builder()
        .env("MODE", "strict")
        .target("prod")
        .build();
    assert_eq!(rebuilt.target, "prod");
    assert_eq!(rebuilt.envs.len(), 2);
    assert_eq!(rebuilt.tags, vec!["default-tag", "canary"]);
    assert_eq!(rebuilt.transforms.len(), 1);
}

#[cfg(all(feature = "with", feature = "getter"))]
#[test]
fn composes_direct_builder_fields_with_scoped_with_and_getter_options() {
    use bok::{Getter, With};

    #[derive(Clone, Debug, Default, PartialEq, Eq, With, Getter, Builder)]
    struct Composed {
        #[bok(field, getter(skip), with(iter))]
        labels: Vec<String>,
        host: String,
    }

    let cfg = Composed::builder().host("api.example.com").build();
    assert_eq!(cfg.labels, Vec::<String>::new());
    assert_eq!(cfg.host(), "api.example.com");

    let updated = cfg.with_labels(["alpha", "beta"]);
    assert_eq!(updated.labels, vec!["alpha", "beta"]);
}

#[test]
fn supports_builder_field_selection_only_and_except() {
    #[derive(Debug, PartialEq, Eq, Builder)]
    #[bok(builder(only(host, port)))]
    struct Selected {
        host: String,
        port: u16,
        #[bok(default = 9_u8)]
        version: u8,
        internal: usize,
    }

    let built = Selected::builder()
        .host("api.example.com")
        .port(443)
        .build();
    assert_eq!(built.host, "api.example.com");
    assert_eq!(built.port, 443);
    assert_eq!(built.version, 9);
    assert_eq!(built.internal, 0);
}

mod parity;
