#[cfg(feature = "defaults-toml")]
mod toml_defaults {
    use std::borrow::Cow;
    use std::collections::{BTreeMap, BTreeSet, VecDeque};
    use std::num::NonZeroU16;
    use std::path::PathBuf;
    use std::time::Duration;

    use bok::{Defaults, With};
    use insta::assert_debug_snapshot;
    use insta::internals::SettingsBindDropGuard;
    use rstest::rstest;

    use crate::common::it_snapshots;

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

    #[rstest]
    fn loads_const_toml_defaults_at_compile_time(_it_snapshots: SettingsBindDropGuard) {
        assert_eq!((CONST_PORT, CONST_TIMEOUT), (8080, Duration::from_secs(15)));
        assert_debug_snapshot!(ServiceDefaults::default());
    }

    #[rstest]
    fn loads_nested_toml_defaults_and_composes_with_derive_with(
        _it_snapshots: SettingsBindDropGuard,
    ) {
        let base = HttpDefaults::default();
        let tuned = base
            .clone()
            .with_host("staging.example.com")
            .with_tls(TlsDefaults::with_allow_insecure);
        assert_debug_snapshot!((base, tuned));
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

    #[rstest]
    fn loads_inline_tables_array_of_tables_and_extended_containers(
        _it_snapshots: SettingsBindDropGuard,
    ) {
        assert_eq!((CONST_OVERRIDE_COUNT, FIRST_MASK), (2, "*.internal"));
        assert_debug_snapshot!((
            ConstInlineDnsDefaults::DEFAULTS,
            RuntimeInlineDnsDefaults::default(),
        ));
    }

    #[rstest]
    #[expect(deprecated, reason = "exercises Defaults on a deprecated struct")]
    fn compiles_cleanly_for_deprecated_defaults_struct() {
        assert_eq!(DeprecatedDefaultsTarget::default().ttl_secs, 300);
    }

    #[cfg(feature = "getter")]
    #[rstest]
    #[case::unicode(true, "›", "✓", '•')]
    #[case::ascii(false, ">", "+", '*')]
    fn loads_multiple_named_presets_into_one_struct(
        #[case] use_unicode: bool,
        #[case] pointer: &str,
        #[case] done: &str,
        #[case] mask: char,
    ) {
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

        let glyphs = if use_unicode {
            let uni = PromptGlyphs::unicode();
            assert_eq!(uni, PromptGlyphs::default());
            uni
        } else {
            PromptGlyphs::ascii()
        };
        assert_eq!(
            (
                glyphs.pointer_glyph(),
                glyphs.done_glyph(),
                glyphs.mask_char()
            ),
            (pointer, done, mask)
        );
        assert_eq!(override_mask(glyphs).mask_char(), '#');
    }
}

#[cfg(feature = "defaults-yaml")]
mod yaml_defaults {
    use std::collections::BTreeMap;
    use std::time::Duration;

    use bok::Defaults;
    use insta::assert_debug_snapshot;
    use insta::internals::SettingsBindDropGuard;
    use rstest::rstest;

    use crate::common::it_snapshots;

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

    #[rstest]
    fn loads_yaml_defaults_with_named_preset_dot_key_and_custom_with(
        _it_snapshots: SettingsBindDropGuard,
    ) {
        assert_debug_snapshot!(YamlHttpDefaults::yaml_preset());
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

    #[rstest]
    fn emits_named_runtime_constructor_alongside_default_impl() {
        let preset = RuntimeNamedDefault::preset();
        assert_eq!(preset, RuntimeNamedDefault::default());
        assert_eq!(
            (preset.host.as_str(), preset.port),
            ("yaml.example.com", 9090)
        );
    }

    #[cfg(feature = "getter")]
    #[rstest]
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
