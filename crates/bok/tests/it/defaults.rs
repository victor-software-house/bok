#[cfg(feature = "defaults-toml")]
mod toml_defaults {
    use std::borrow::Cow;
    use std::collections::{BTreeMap, BTreeSet, VecDeque};
    use std::num::NonZeroU16;
    use std::path::PathBuf;
    use std::time::Duration;

    use bok::{Defaults, With};

    #[derive(Clone, Copy, Debug, PartialEq, Defaults)]
    #[bok(file = "tests/fixtures/defaults.toml", section = "service", const)]
    struct ServiceDefaults {
        name: &'static str,
        port: u16,
        enabled: bool,
        delimiter: char,
        timeout: Duration,
        max_conns: NonZeroU16,
        allowed_hosts: &'static [&'static str],
        ports: [u16; 2],
        ratio: f64,
        optional_tag: Option<&'static str>,
    }

    const CONST_PORT: u16 = ServiceDefaults::DEFAULTS.port;
    const CONST_TIMEOUT: Duration = ServiceDefaults::defaults().timeout;

    #[derive(Clone, Debug, PartialEq, Eq, Defaults, With)]
    #[bok(file = "tests/fixtures/defaults.toml", section = "http.tls")]
    struct TlsDefaults {
        allow_insecure: bool,
        min_version: Cow<'static, str>,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Defaults, With)]
    #[bok(file = "tests/fixtures/defaults.toml", section = "http", allow_unknown)]
    struct HttpDefaults {
        host: String,
        ca_bundle: PathBuf,
        #[bok(key = "timeouts.connect")]
        connect_timeout: Duration,
        tags: BTreeSet<String>,
        headers: BTreeMap<String, String>,
        #[bok(nested)]
        tls: TlsDefaults,
        #[bok(default = 5_u8)]
        retries: u8,
        #[bok(defaults(skip))]
        runtime_counter: usize,
    }

    #[test]
    fn loads_const_toml_defaults_at_compile_time() {
        assert_eq!(CONST_PORT, 8080);
        assert_eq!(CONST_TIMEOUT, Duration::from_secs(15));

        let svc = ServiceDefaults::default();
        assert_eq!(svc.name, "bok-service");
        assert!(svc.enabled);
        assert_eq!(svc.delimiter, ',');
        assert_eq!(svc.max_conns.get(), 64);
        assert_eq!(svc.allowed_hosts, &["localhost", "127.0.0.1"]);
        assert_eq!(svc.ports, [80, 443]);
        assert!((svc.ratio - 0.75).abs() < f64::EPSILON);
        assert_eq!(svc.optional_tag, None);
    }

    #[test]
    fn loads_nested_toml_defaults_and_composes_with_derive_with() {
        let base = HttpDefaults::default();
        assert_eq!(base.host, "api.example.com");
        assert_eq!(base.ca_bundle, PathBuf::from("/etc/ssl/cert.pem"));
        assert_eq!(base.connect_timeout, Duration::from_millis(250));
        assert_eq!(
            base.tags,
            BTreeSet::from([String::from("fast"), String::from("typed")])
        );
        assert_eq!(
            base.headers,
            BTreeMap::from([
                (String::from("accept"), String::from("application/json")),
                (String::from("x-client"), String::from("bok")),
            ])
        );
        assert!(!base.tls.allow_insecure);
        assert_eq!(base.tls.min_version, "1.3");
        assert_eq!(base.retries, 5);
        assert_eq!(base.runtime_counter, 0);

        let tuned = base
            .with_host("staging.example.com")
            .with_tls(TlsDefaults::with_allow_insecure);
        assert_eq!(tuned.host, "staging.example.com");
        assert!(tuned.tls.allow_insecure);
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct StaticOverride {
        mask: &'static str,
        ip: &'static str,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct ConstUpstream<'a> {
        host: &'a str,
        port: u16,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Defaults)]
    #[bok(
        file = "tests/fixtures/inline_defaults.toml",
        section = "dns",
        allow_unknown,
        const
    )]
    struct ConstInlineDnsDefaults {
        ttl_secs: u16,
        #[bok(inline)]
        upstream: ConstUpstream<'static>,
        #[bok(inline)]
        overrides: &'static [StaticOverride],
    }

    const CONST_OVERRIDE_COUNT: usize = ConstInlineDnsDefaults::DEFAULTS.overrides.len();
    const FIRST_MASK: &str = ConstInlineDnsDefaults::DEFAULTS.overrides[0].mask;

    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    struct RouteEntry {
        host: String,
        port: u16,
    }

    #[derive(Clone, Debug, PartialEq, Eq, Defaults)]
    #[bok(file = "tests/fixtures/inline_defaults.toml", section = "dns")]
    struct RuntimeInlineDnsDefaults {
        ttl_secs: u16,
        fallback: Box<str>,
        queue: VecDeque<String>,
        #[bok(inline)]
        upstream: RouteEntry,
        #[bok(inline)]
        overrides: Vec<StaticOverride>,
        #[bok(inline)]
        routes: BTreeMap<String, RouteEntry>,
        #[bok(inline(default))]
        missing_optional_route: Option<RouteEntry>,
    }

    #[deprecated(since = "0.0.1", note = "use ConstInlineDnsDefaults instead")]
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Defaults)]
    #[bok(
        file = "tests/fixtures/inline_defaults.toml",
        section = "dns",
        allow_unknown,
        const
    )]
    struct DeprecatedDefaultsTarget {
        ttl_secs: u16,
    }

    #[test]
    fn loads_inline_tables_array_of_tables_and_extended_containers() {
        assert_eq!(CONST_OVERRIDE_COUNT, 2);
        assert_eq!(FIRST_MASK, "*.internal");
        assert_eq!(
            ConstInlineDnsDefaults::DEFAULTS.upstream.host,
            "dns.example.com"
        );
        assert_eq!(ConstInlineDnsDefaults::DEFAULTS.upstream.port, 853);
        assert_eq!(
            ConstInlineDnsDefaults::DEFAULTS.overrides[1],
            StaticOverride {
                mask: "*.staging",
                ip: "198.51.100.53",
            }
        );

        let rt = RuntimeInlineDnsDefaults::default();
        assert_eq!(rt.ttl_secs, 300);
        assert_eq!(&*rt.fallback, "1.1.1.1");
        assert_eq!(
            rt.queue,
            VecDeque::from([String::from("primary"), String::from("secondary")])
        );
        assert_eq!(
            rt.upstream,
            RouteEntry {
                host: String::from("dns.example.com"),
                port: 853,
            }
        );
        assert_eq!(rt.overrides.len(), 2);
        assert_eq!(rt.routes.get("api").map(|r| r.port), Some(8443));
        assert_eq!(
            rt.routes.get("web").map(|r| r.host.as_str()),
            Some("web.internal")
        );
        assert_eq!(rt.missing_optional_route, None);
    }

    #[test]
    #[expect(deprecated, reason = "exercises Defaults on a deprecated struct")]
    fn compiles_cleanly_for_deprecated_defaults_struct() {
        assert_eq!(DeprecatedDefaultsTarget::default().ttl_secs, 300);
    }

    #[cfg(feature = "getter")]
    #[test]
    fn loads_multiple_named_presets_into_one_struct_without_twin_types() {
        use bok::Getter;

        #[derive(Clone, Debug, PartialEq, Eq, Defaults, With, Getter)]
        #[bok(
            defaults(
                file = "tests/fixtures/glyphs.toml",
                preset(section = "unicode", default),
                preset(section = "ascii"),
            ),
            with(no_prefix),
            getter(suffix = "_glyph")
        )]
        struct PromptGlyphs {
            pointer: String,
            done: String,
            #[bok(with(const), getter(rename = "mask_char", no_suffix))]
            mask: char,
        }

        const fn override_mask(glyphs: PromptGlyphs) -> PromptGlyphs {
            glyphs.mask('#')
        }

        let uni = PromptGlyphs::unicode();
        assert_eq!(uni, PromptGlyphs::default());
        assert_eq!(uni.pointer_glyph(), "›");
        assert_eq!(uni.done_glyph(), "✓");
        assert_eq!(uni.mask_char(), '•');

        let ascii = PromptGlyphs::ascii();
        assert_eq!(ascii.pointer_glyph(), ">");
        assert_eq!(ascii.done_glyph(), "+");
        assert_eq!(ascii.mask_char(), '*');

        assert_eq!(override_mask(ascii).mask_char(), '#');
    }
}

#[cfg(feature = "defaults-yaml")]
mod yaml_defaults {
    use std::collections::BTreeMap;
    use std::time::Duration;

    use bok::Defaults;

    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Port(u16);

    #[derive(Clone, Debug, PartialEq, Eq, Defaults)]
    #[bok(
        file = "tests/fixtures/defaults.yaml",
        section = "http",
        no_default,
        fn_name = "yaml_preset"
    )]
    struct YamlHttpDefaults {
        host: String,
        #[bok(map = |raw: u16| Port(raw))]
        port: Port,
        enabled: bool,
        timeout: Duration,
        label: String,
        tags: Vec<String>,
        headers: BTreeMap<String, String>,
        optional_banner: Option<String>,
        #[bok(key = "timeouts.read")]
        read_timeout: Duration,
    }

    #[test]
    fn loads_yaml_defaults_with_named_preset_dot_key_and_custom_with() {
        let preset = YamlHttpDefaults::yaml_preset();
        assert_eq!(preset.host, "yaml.example.com");
        assert_eq!(preset.port, Port(9090));
        assert!(preset.enabled);
        assert_eq!(preset.timeout, Duration::from_secs(120));
        assert_eq!(preset.label, "yaml-preset");
        assert_eq!(preset.tags, vec!["yaml", "zero-runtime"]);
        assert_eq!(
            preset.headers,
            BTreeMap::from([(String::from("accept"), String::from("application/yaml"))])
        );
        assert_eq!(preset.optional_banner, None);
        assert_eq!(preset.read_timeout, Duration::from_millis(500));
    }

    #[derive(Clone, Debug, PartialEq, Eq, Defaults)]
    #[bok(
        file = "tests/fixtures/defaults.yaml",
        section = "http",
        allow_unknown,
        fn_name = "preset",
        vis = pub(crate)
    )]
    struct RuntimeNamedDefault {
        host: String,
        port: u16,
    }

    #[test]
    fn emits_named_runtime_constructor_alongside_default_impl() {
        assert_eq!(
            RuntimeNamedDefault::preset(),
            RuntimeNamedDefault::default()
        );
        assert_eq!(RuntimeNamedDefault::preset().host, "yaml.example.com");
        assert_eq!(RuntimeNamedDefault::preset().port, 9090);
    }

    #[cfg(feature = "getter")]
    #[test]
    fn omits_unrequested_defaults_method_to_avoid_field_and_method_collisions() {
        use bok::Getter;

        #[derive(Clone, Debug, PartialEq, Eq, Defaults, Getter)]
        #[bok(file = "tests/fixtures/defaults.yaml", section = "http", allow_unknown)]
        struct WithDefaultsField {
            #[bok(key = "host")]
            defaults: String,
        }

        #[derive(Clone, Debug, PartialEq, Eq, Defaults)]
        #[bok(file = "tests/fixtures/defaults.yaml", section = "http", allow_unknown)]
        struct WithCustomDefaultsMethod {
            host: String,
        }

        impl WithCustomDefaultsMethod {
            fn defaults() -> Self {
                Self {
                    host: String::from("custom"),
                }
            }
        }

        let field_cfg = WithDefaultsField::default();
        assert_eq!(field_cfg.defaults(), "yaml.example.com");
        assert_eq!(WithCustomDefaultsMethod::default().host, "yaml.example.com");
        assert_eq!(WithCustomDefaultsMethod::defaults().host, "custom");
    }
}
