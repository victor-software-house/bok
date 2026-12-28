//! Verifies generated code across all five derives and `#[bok::builder]`
//! compiles with zero warnings under strict compiler and Clippy lints.

#![deny(
    warnings,
    clippy::multiple_inherent_impl,
    unsafe_op_in_unsafe_fn,
    missing_docs,
    unused_qualifications,
    unreachable_pub
)]

use core::str::FromStr;

use bok::{Builder, EnumStr, Getter, With};
use rstest::rstest;

/// Strictly linted builder struct.
#[derive(Clone, Debug, PartialEq, Eq, Builder)]
#[bok(derive(Clone, Debug, PartialEq, Eq), builder(getter))]
pub(crate) struct StrictBuilderRecord {
    /// Target host.
    #[bok(start_fn)]
    pub(crate) host: String,
    /// Target port.
    pub(crate) port: u16,
    /// Enable transport security.
    pub(crate) tls: bool,
    /// Optional tag.
    pub(crate) tag: Option<String>,
    /// Retry limit.
    #[bok(default = 2_u8)]
    pub(crate) retries: u8,
}

/// Strictly linted fluent updater struct.
#[derive(Clone, Debug, Default, PartialEq, Eq, With)]
pub(crate) struct StrictWithRecord {
    /// Target host.
    pub(crate) host: String,
    /// Enable transport security.
    pub(crate) tls: bool,
    /// Labels.
    #[bok(each = "add_label", into)]
    pub(crate) labels: Vec<String>,
}

/// Strictly linted getter struct.
#[derive(Clone, Debug, Default, PartialEq, Eq, Getter)]
#[bok(mut)]
pub(crate) struct StrictGetterRecord {
    /// Target host.
    pub(crate) host: String,
    /// Target port.
    pub(crate) port: u16,
}

/// Strictly linted string enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumStr)]
#[bok(trim, case_insensitive, serde)]
pub(crate) enum StrictMode {
    /// Fast path.
    #[bok(aliases("f", "quick"))]
    Fast,
    /// Safe path.
    Safe,
}

/// Strictly linted builder free function.
#[bok::builder]
#[must_use]
pub(crate) fn strict_endpoint(host: &str, port: u16, tls: bool) -> String {
    format!("{host}:{port}?tls={tls}")
}

/// Strictly linted method host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StrictService {
    /// Base URL.
    base: String,
}

#[bok::builder]
impl StrictService {
    /// Builds a request URL.
    #[builder]
    #[must_use]
    pub(crate) fn request_url(&self, path: &str, #[bok(default = 1_u8)] retries: u8) -> String {
        format!("{}{path}?retries={retries}", self.base)
    }
}

#[cfg(feature = "defaults-toml")]
#[derive(Clone, Copy, Debug, PartialEq, bok::Defaults)]
#[bok(
    file = "tests/fixtures/defaults.toml",
    section = "service",
    allow_unknown,
    const
)]
pub(crate) struct StrictDefaultsRecord {
    /// Service name.
    pub(crate) name: &'static str,
    /// Service port.
    pub(crate) port: u16,
}

#[cfg(feature = "partial")]
/// Strictly linted partial overlay target.
#[derive(Clone, Debug, Default, PartialEq, Eq, bok::Partial)]
#[bok(partial(derive(Clone, Debug, PartialEq, Eq)))]
pub(crate) struct StrictPartialRecord {
    /// Target host.
    pub(crate) host: String,
    /// Optional tag.
    pub(crate) tag: Option<u16>,
}

#[cfg(feature = "partial")]
/// Strictly linted partial target where only a field is deprecated.
#[derive(Clone, Debug, Default, PartialEq, Eq, bok::Partial)]
pub(crate) struct StrictPartialFieldDeprecated {
    /// Legacy port.
    #[deprecated(since = "0.0.1", note = "use port")]
    pub(crate) old_port: u16,
    /// Active port.
    pub(crate) port: u16,
}

#[rstest]
fn passes_strict_compiler_and_clippy_lints_for_every_macro() {
    let builder = StrictBuilderRecord::builder("api.example.com")
        .port(443)
        .tls()
        .tag("v1");
    assert_eq!(builder.get_host(), "api.example.com");
    let built = builder.build();
    assert_eq!(built.port, 443);
    assert_eq!(built.retries, 2);

    let updated = StrictWithRecord::default()
        .with_host("edge.example.com")
        .with_tls()
        .add_label("prod");
    assert_eq!(updated.labels, vec!["prod"]);

    let mut getters = StrictGetterRecord {
        host: String::from("a"),
        port: 80,
    };
    *getters.port_mut() = 8080;
    assert_eq!(getters.host(), "a");
    assert_eq!(getters.port(), 8080);

    assert_eq!(StrictMode::from_str(" F "), Ok(StrictMode::Fast));
    assert_eq!(
        strict_endpoint().host("h").port(443).tls().call(),
        "h:443?tls=true"
    );

    let svc = StrictService {
        base: String::from("https://api.example.com"),
    };
    assert_eq!(
        svc.request_url().path("/health").call(),
        "https://api.example.com/health?retries=1"
    );

    #[cfg(feature = "defaults-toml")]
    {
        assert_eq!(StrictDefaultsRecord::DEFAULTS.name, "bok-service");
        assert_eq!(StrictDefaultsRecord::DEFAULTS.port, 8080);
    }

    #[cfg(feature = "partial")]
    {
        let base = StrictPartialRecord::default();
        let next = base.with_partial(PartialStrictPartialRecord {
            host: Some(String::from("edge.example.com")),
            tag: Some(9),
        });
        assert_eq!(next.host, "edge.example.com");
        assert_eq!(next.tag, Some(9));

        let migrated = StrictPartialFieldDeprecated::default().with_partial(
            PartialStrictPartialFieldDeprecated {
                port: Some(443),
                ..PartialStrictPartialFieldDeprecated::default()
            },
        );
        assert_eq!(migrated.port, 443);
    }
}
