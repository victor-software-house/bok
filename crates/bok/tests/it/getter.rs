use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use bok::{Getter, With};
use insta::internals::SettingsBindDropGuard;
use insta::{assert_debug_snapshot, assert_snapshot};
use rstest::{Context, fixture, rstest};

use crate::common::{case_settings, it_snapshots};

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

#[fixture]
fn client_config() -> ClientConfig<'static> {
    ClientConfig::default()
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
        .set_type("http")
}

#[rstest]
fn exposes_smart_borrowed_views_and_composes_with_derive_with(
    _it_snapshots: SettingsBindDropGuard,
    mut client_config: ClientConfig<'static>,
) {
    client_config
        .headers_mut()
        .insert(String::from("x-trace"), String::from("abc"));
    let raw_host_ref: &String = client_config.raw_host();
    let primary_views = (
        client_config.timeout(),
        client_config.host(),
        client_config.ca_bundle(),
        client_config.ports(),
        client_config.label(),
        client_config.policy(),
        raw_host_ref,
        client_config.boxed_name(),
    );
    let extra_views = (
        client_config.user_agent(),
        client_config.tls_cert(),
        client_config.backup_ports(),
        client_config.retries(),
        client_config.extra(),
        client_config.headers(),
        client_config.r#type(),
        client_config.write_only,
    );
    assert_debug_snapshot!((primary_views, extra_views));
}

#[rstest]
fn supports_struct_level_ref_and_mut_getters() {
    let mut rec = RefMutRecord {
        id: 42,
        name: String::from("alpha"),
    };
    let id_ref: &u64 = rec.id();
    let name_ref: &String = rec.name();
    assert_eq!((*id_ref, name_ref.as_str()), (42, "alpha"));

    rec.name_mut().push_str("-beta");
    assert_eq!(rec.name(), "alpha-beta");
}

#[rstest]
fn exact_setter_keeps_smart_getter_views() {
    let ortho = OrthogonalExactRecord::default()
        .with_host(String::from("ortho.example.com"))
        .with_port(8080);
    let ortho_host: &str = ortho.host();
    let ortho_port: u16 = ortho.port();
    assert_eq!((ortho_host, ortho_port), ("ortho.example.com", 8080));
}

#[rstest]
fn supports_scoped_getter_prefix_and_no_prefix() {
    let prefixed = PrefixedRecord {
        count: 7,
        bare_count: 9,
    };
    assert_eq!((prefixed.get_count(), prefixed.bare_count()), (7, 9));
}

#[cfg(feature = "defaults-toml")]
#[rstest]
fn composes_defaults_with_and_getters_together(_it_snapshots: SettingsBindDropGuard) {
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
    let views = (
        svc.name(),
        svc.port(),
        svc.enabled(),
        svc.timeout(),
        svc.max_conns(),
        svc.delimiter(),
        svc.optional_tag(),
    );
    assert_debug_snapshot!(views, @r#"
    (
        "bok-service",
        9090,
        true,
        15s,
        64,
        ',',
        None,
    )
    "#);
}

#[rstest]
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

#[rstest]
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

#[rstest]
fn supports_suffix_cfg_forwarding_and_mut_suffix() {
    let mut holder = SuffixedHolder {
        port: 80,
        host: String::from("api.example.com"),
        raw_port: 8080,
    };
    *holder.port_val_mut() = 443;
    assert_eq!(
        (holder.port_val(), holder.host_val(), holder.raw_port()),
        (443, "api.example.com", 8080)
    );
}

#[derive(Clone, Copy)]
enum SelectionMode {
    OnlyNamed,
    OnlyMarked,
    Except,
}

#[rstest]
#[case::only_named(SelectionMode::OnlyNamed)]
#[case::only_marked(SelectionMode::OnlyMarked)]
#[case::except(SelectionMode::Except)]
fn supports_getter_field_selection(#[context] ctx: Context, #[case] mode: SelectionMode) {
    let rendered = match mode {
        SelectionMode::OnlyNamed => {
            let rel = ReleaseRecord {
                id: 42,
                html_url: String::from("https://example.com/r/42"),
                tag_name: String::from("v1.0.0"),
                draft: false,
            };
            format!(
                "id={} url={} tag={} draft={}",
                rel.id(),
                rel.url(),
                rel.tag_name,
                rel.draft
            )
        }
        SelectionMode::OnlyMarked => {
            let marked = MarkedRecord {
                id: 7,
                html_url: String::from("https://example.com/m/7"),
                hidden: String::from("nope"),
            };
            format!(
                "id={} url={} hidden={}",
                marked.id(),
                marked.url(),
                marked.hidden
            )
        }
        SelectionMode::Except => {
            let except = ExceptRecord {
                host: String::from("api.example.com"),
                secret: String::from("s3cr3t"),
            };
            format!("host={} secret={}", except.host(), except.secret)
        }
    };
    case_settings(&ctx).bind(|| assert_snapshot!(rendered));
}

#[rstest]
#[expect(deprecated, reason = "exercises Getter on a deprecated struct")]
fn compiles_cleanly_for_deprecated_getters_struct() {
    let target = DeprecatedGetterTarget { port: 8080 };
    assert_eq!(target.port(), 8080);
}
