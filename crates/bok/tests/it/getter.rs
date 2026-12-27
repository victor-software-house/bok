use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bok::{Getter, With};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum RetryPolicy {
    #[default]
    Fixed,
    Backoff,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, With, Getter)]
#[bok(with(prefix = "set_"))]
struct ClientConfig<'a> {
    /// Time to wait for a reply.
    timeout: Duration,
    host: String,
    ca_bundle: PathBuf,
    ports: Vec<u16>,
    user_agent: Option<String>,
    tls_cert: Option<PathBuf>,
    backup_ports: Option<Vec<u16>>,
    retries: Option<u8>,
    extra: Option<BTreeMap<String, String>>,
    label: &'a str,
    #[bok(copy)]
    policy: RetryPolicy,
    #[bok(getter(ref))]
    raw_host: String,
    #[bok(deref)]
    boxed_name: Box<str>,
    #[bok(mut, iter)]
    headers: BTreeMap<String, String>,
    #[bok(getter(skip))]
    write_only: usize,
    r#type: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Getter)]
#[bok(mut, ref)]
struct RefMutRecord {
    #[bok(no_mut)]
    id: u64,
    name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, With, Getter)]
#[bok(exact)]
struct OrthogonalExactRecord {
    host: String,
    port: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Getter)]
#[bok(getter(prefix = "get_"))]
struct PrefixedRecord {
    count: u32,
    #[bok(getter(no_prefix))]
    bare_count: u32,
}

#[test]
fn exposes_smart_borrowed_views_and_composes_with_derive_with() {
    let mut cfg = ClientConfig::default()
        .set_timeout(Duration::from_secs(15))
        .set_host("api.example.com")
        .set_ca_bundle("/etc/ssl/cert.pem")
        .set_ports(vec![80, 443])
        .set_user_agent("bok/0.1")
        .set_tls_cert("/etc/ssl/client.pem")
        .set_backup_ports(vec![8080])
        .set_retries(3)
        .set_extra(BTreeMap::from([(String::from("k"), String::from("v"))]))
        .set_label("primary")
        .set_policy(RetryPolicy::Backoff)
        .set_raw_host("raw.example.com")
        .set_boxed_name(Box::from("boxed"))
        .set_headers([("accept", "application/json")])
        .set_write_only(99)
        .set_type("http");

    assert_eq!(cfg.timeout(), Duration::from_secs(15));
    assert_eq!(cfg.host(), "api.example.com");
    assert_eq!(cfg.ca_bundle(), Path::new("/etc/ssl/cert.pem"));
    assert_eq!(cfg.ports(), &[80, 443]);
    assert_eq!(cfg.user_agent(), Some("bok/0.1"));
    assert_eq!(cfg.tls_cert(), Some(Path::new("/etc/ssl/client.pem")));
    assert_eq!(cfg.backup_ports(), Some([8080].as_slice()));
    assert_eq!(cfg.retries(), Some(3));
    assert_eq!(
        cfg.extra().and_then(|map| map.get("k")).map(String::as_str),
        Some("v")
    );
    assert_eq!(cfg.label(), "primary");
    assert_eq!(cfg.policy(), RetryPolicy::Backoff);
    let raw_host_ref: &String = cfg.raw_host();
    assert_eq!(raw_host_ref, "raw.example.com");
    assert_eq!(cfg.boxed_name(), "boxed");
    assert_eq!(cfg.r#type(), "http");
    assert_eq!(cfg.write_only, 99);

    cfg.headers_mut()
        .insert(String::from("x-trace"), String::from("abc"));
    assert_eq!(
        cfg.headers().get("x-trace").map(String::as_str),
        Some("abc")
    );
}

#[test]
fn supports_struct_level_ref_mut_exact_orthogonality_and_scoped_prefix() {
    let mut rec = RefMutRecord {
        id: 42,
        name: String::from("alpha"),
    };
    let id_ref: &u64 = rec.id();
    let name_ref: &String = rec.name();
    assert_eq!(*id_ref, 42);
    assert_eq!(name_ref, "alpha");

    rec.name_mut().push_str("-beta");
    assert_eq!(rec.name(), "alpha-beta");

    // `exact` applies strictly to setter inputs and does not disable smart
    // borrowed views on `Getters`.
    let ortho = OrthogonalExactRecord::default()
        .with_host(String::from("ortho.example.com"))
        .with_port(8080);
    let ortho_host: &str = ortho.host();
    let ortho_port: u16 = ortho.port();
    assert_eq!(ortho_host, "ortho.example.com");
    assert_eq!(ortho_port, 8080);

    let prefixed = PrefixedRecord {
        count: 7,
        bare_count: 9,
    };
    assert_eq!(prefixed.get_count(), 7);
    assert_eq!(prefixed.bare_count(), 9);
}

#[cfg(feature = "defaults-toml")]
#[test]
fn composes_defaults_with_and_getters_together() {
    use core::num::NonZeroU16;

    use bok::Defaults;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, Defaults, With, Getter)]
    #[bok(
        file = "tests/fixtures/defaults.toml",
        section = "service",
        const,
        allow_unknown,
        with(prefix = "set_")
    )]
    struct ComposedService {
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

    let svc = ComposedService::default().set_port(9090);
    assert_eq!(svc.name(), "bok-service");
    assert_eq!(svc.port(), 9090);
    assert!(svc.enabled());
    assert_eq!(svc.timeout(), Duration::from_secs(15));
    assert_eq!(svc.max_conns().get(), 64);
    assert_eq!(svc.delimiter(), ',');
    assert_eq!(svc.optional_tag(), None);
}

#[test]
fn borrows_mutable_reference_fields_without_moving_out_of_self() {
    #[derive(Getter)]
    struct MutRefHolder<'a> {
        buf: &'a mut [u8],
        opt_buf: Option<&'a mut [u8]>,
    }

    let mut primary = [1_u8, 2, 3];
    let mut secondary = [4_u8, 5];
    let holder = MutRefHolder {
        buf: &mut primary,
        opt_buf: Some(&mut secondary),
    };

    let primary_ref: &&mut [u8] = holder.buf();
    let secondary_ref: Option<&&mut [u8]> = holder.opt_buf();
    assert_eq!(&**primary_ref, &[1, 2, 3]);
    assert_eq!(secondary_ref.map(|slice| &**slice), Some(&[4, 5][..]));
}

#[test]
fn exposes_const_copy_ref_and_mut_getters() {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Getter)]
    #[bok(mut)]
    struct Counter {
        count: u16,
        #[bok(ref)]
        tag: u8,
    }

    const fn bump_and_read() -> (u16, u8) {
        let mut counter = Counter { count: 10, tag: 3 };
        *counter.count_mut() += 5;
        (counter.count(), *counter.tag())
    }

    const RESULT: (u16, u8) = bump_and_read();
    assert_eq!(RESULT, (15, 3));
}

#[derive(Clone, Debug, PartialEq, Eq, Getter)]
#[bok(getter(suffix = "_val"), mut)]
struct SuffixedHolder {
    port: u16,
    host: String,
    #[bok(getter(no_suffix))]
    raw_port: u16,
    #[cfg(any())]
    disabled: u8,
}

#[deprecated(since = "0.0.1", note = "use SuffixedHolder instead")]
#[derive(Clone, Debug, PartialEq, Eq, Getter)]
struct DeprecatedGetterTarget {
    port: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Getter)]
#[bok(getter(only(id, html_url)))]
struct ReleaseRecord {
    id: u64,
    #[bok(getter(rename = "url"))]
    html_url: String,
    tag_name: String,
    draft: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Getter)]
#[bok(getter(only))]
struct MarkedRecord {
    #[bok(getter)]
    id: u64,
    #[bok(getter(rename = "url"))]
    html_url: String,
    hidden: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Getter)]
#[bok(getter(except(secret)))]
struct ExceptRecord {
    host: String,
    secret: String,
}

#[test]
fn supports_suffix_cfg_forwarding_and_deprecated_getters() {
    let mut holder = SuffixedHolder {
        port: 80,
        host: String::from("api.example.com"),
        raw_port: 8080,
    };
    assert_eq!(holder.port_val(), 80);
    assert_eq!(holder.host_val(), "api.example.com");
    assert_eq!(holder.raw_port(), 8080);
    *holder.port_val_mut() = 443;
    assert_eq!(holder.port_val(), 443);
}

#[test]
fn supports_field_selection_only_marked_and_except() {
    let rel = ReleaseRecord {
        id: 42,
        html_url: String::from("https://example.com/r/42"),
        tag_name: String::from("v1.0.0"),
        draft: false,
    };
    assert_eq!(rel.id(), 42);
    assert_eq!(rel.url(), "https://example.com/r/42");
    assert_eq!(rel.tag_name, "v1.0.0");
    assert!(!rel.draft);

    let marked = MarkedRecord {
        id: 7,
        html_url: String::from("https://example.com/m/7"),
        hidden: String::from("nope"),
    };
    assert_eq!(marked.id(), 7);
    assert_eq!(marked.url(), "https://example.com/m/7");
    assert_eq!(marked.hidden, "nope");

    let except = ExceptRecord {
        host: String::from("api.example.com"),
        secret: String::from("s3cr3t"),
    };
    assert_eq!(except.host(), "api.example.com");
    assert_eq!(except.secret, "s3cr3t");
}

#[test]
#[expect(deprecated, reason = "exercises Getter on a deprecated struct")]
fn compiles_cleanly_for_deprecated_getters_struct() {
    let target = DeprecatedGetterTarget { port: 8080 };
    assert_eq!(target.port(), 8080);
}
