use std::path::PathBuf;

use bok::Partial;
use rstest::rstest;

#[derive(Clone, Debug, Default, PartialEq, Eq, Partial)]
#[bok(partial(derive(Clone, Debug, PartialEq, Eq)))]
struct TlsConfig {
    /// Allow self-signed certs.
    allow_insecure: bool,
    min_version: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Partial)]
#[bok(partial(derive(Clone, Debug, PartialEq, Eq)))]
struct ServiceConfig {
    /// Host name.
    host: String,
    port: u16,
    ca_bundle: Option<PathBuf>,
    #[bok(partial(nested))]
    tls: TlsConfig,
    #[bok(partial(skip))]
    runtime_id: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Partial)]
#[bok(partial(
    name = "NullablePatch",
    wrap_option,
    derive(Clone, Debug, PartialEq, Eq)
))]
struct NullableRecord {
    label: String,
    tag: Option<String>,
    #[bok(partial(flatten_option))]
    note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Partial)]
#[bok(partial(no_prefix, suffix = "Overlay", derive(Clone, Debug, PartialEq, Eq)))]
struct GenericPacket<'a, T, const N: usize> {
    label: &'a str,
    samples: [T; N],
}

#[derive(Clone, Debug, PartialEq, Eq, Partial)]
#[bok(partial(name = "CustomLeafPatch", derive(Clone, Debug, PartialEq, Eq)))]
struct Leaf {
    retries: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Partial)]
#[bok(partial(derive(Clone, Debug, PartialEq, Eq)))]
struct ParentWithCustomNested {
    #[bok(partial(nested = CustomLeafPatch))]
    leaf: Leaf,
}

#[derive(Clone, Debug, PartialEq, Eq, Partial)]
#[bok(partial(no_default, derive(Clone, Debug, PartialEq, Eq)))]
struct ManualDefaultHost {
    count: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Partial)]
#[bok(partial(derive(Clone, Debug, PartialEq, Eq)))]
struct AllSkipped {
    #[bok(partial(skip))]
    internal: u64,
}

#[deprecated(since = "0.0.1", note = "use ServiceConfig")]
#[derive(Clone, Debug, Default, PartialEq, Eq, Partial)]
#[bok(partial(derive(Clone, Debug, PartialEq, Eq)))]
struct DeprecatedRecord {
    port: u16,
}

#[test]
fn applies_and_merges_flat_and_nested_partials() {
    let base = ServiceConfig {
        host: String::from("api.example.com"),
        port: 443,
        ca_bundle: Some(PathBuf::from("/etc/ssl/ca.pem")),
        tls: TlsConfig {
            allow_insecure: false,
            min_version: String::from("1.2"),
        },
        runtime_id: 99,
    };

    let empty = PartialServiceConfig::default();
    assert!(empty.is_empty());
    assert_eq!(base.clone().with_partial(empty), base);

    let nested_empty = PartialServiceConfig {
        tls: Some(PartialTlsConfig::default()),
        ..PartialServiceConfig::default()
    };
    assert!(nested_empty.is_empty());

    let layer_one = PartialServiceConfig {
        host: Some(String::from("staging.example.com")),
        tls: Some(PartialTlsConfig {
            min_version: Some(String::from("1.3")),
            ..PartialTlsConfig::default()
        }),
        ..PartialServiceConfig::default()
    };
    assert!(!layer_one.is_empty());

    let layer_two = PartialServiceConfig {
        port: Some(8443),
        tls: Some(PartialTlsConfig {
            allow_insecure: Some(true),
            ..PartialTlsConfig::default()
        }),
        ..PartialServiceConfig::default()
    };

    let merged = layer_one.merged(layer_two);
    assert_eq!(merged.host.as_deref(), Some("staging.example.com"));
    assert_eq!(merged.port, Some(8443));
    assert_eq!(
        merged.tls,
        Some(PartialTlsConfig {
            allow_insecure: Some(true),
            min_version: Some(String::from("1.3")),
        })
    );

    let mut applied = base;
    applied.apply_partial(merged);
    assert_eq!(applied.host, "staging.example.com");
    assert_eq!(applied.port, 8443);
    assert_eq!(applied.ca_bundle, Some(PathBuf::from("/etc/ssl/ca.pem")));
    assert!(applied.tls.allow_insecure);
    assert_eq!(applied.tls.min_version, "1.3");
    assert_eq!(applied.runtime_id, 99);
}

enum TagAction {
    Unset,
    Clear,
    Replace(&'static str),
}

#[rstest]
#[case::unset(TagAction::Unset, Some("keep"))]
#[case::clear(TagAction::Clear, None)]
#[case::replace(TagAction::Replace("next"), Some("next"))]
fn wrap_option_distinguishes_unset_clear_and_replace(
    #[case] action: TagAction,
    #[case] expected: Option<&str>,
) {
    let base = NullableRecord {
        label: String::from("a"),
        tag: Some(String::from("keep")),
        note: Some(String::from("stay")),
    };
    let tag = match action {
        TagAction::Unset => None,
        TagAction::Clear => Some(None),
        TagAction::Replace(next) => Some(Some(String::from(next))),
    };
    let patch = NullablePatch {
        tag,
        note: Some(String::from("updated")),
        ..NullablePatch::default()
    };
    let next = base.with_partial(patch);
    assert_eq!(next.label, "a");
    assert_eq!(next.tag.as_deref(), expected);
    assert_eq!(next.note.as_deref(), Some("updated"));
}

#[test]
fn supports_generics_custom_nested_no_default_and_all_skipped() {
    let packet = GenericPacket {
        label: "v1",
        samples: [1_u8, 2],
    };
    let overlay = GenericPacketOverlay {
        label: Some("v2"),
        samples: None,
    };
    let updated = packet.with_partial(overlay);
    assert_eq!(updated.label, "v2");
    assert_eq!(updated.samples, [1, 2]);

    let parent = ParentWithCustomNested {
        leaf: Leaf { retries: 1 },
    };
    let patched = parent.with_partial(PartialParentWithCustomNested {
        leaf: Some(CustomLeafPatch { retries: Some(5) }),
    });
    assert_eq!(patched.leaf.retries, 5);

    let manual =
        ManualDefaultHost { count: 2 }.with_partial(PartialManualDefaultHost { count: Some(9) });
    assert_eq!(manual.count, 9);

    let mut skipped = AllSkipped { internal: 7 };
    let mut empty_patch = PartialAllSkipped::default();
    assert!(empty_patch.is_empty());
    empty_patch.merge(PartialAllSkipped::default());
    skipped.apply_partial(empty_patch);
    assert_eq!(skipped.internal, 7);
}

#[cfg(all(feature = "builder", feature = "with", feature = "getter"))]
#[test]
fn composes_partial_with_builder_with_and_getter() {
    use bok::{Builder, Getter, With};

    #[derive(Clone, Debug, PartialEq, Eq, Builder, With, Getter, Partial)]
    #[bok(
        with(prefix = "set_"),
        partial(derive(Clone, Debug, PartialEq, Eq, With, Getter))
    )]
    struct Composed {
        host: String,
        port: u16,
    }

    let cfg = Composed::builder().host("a.example.com").port(80).build();
    let patch = PartialComposed::default().with_port(443);
    assert_eq!(patch.port(), Some(443));
    let updated = cfg.with_partial(patch).set_host("b.example.com");
    assert_eq!(updated.host(), "b.example.com");
    assert_eq!(updated.port(), 443);
}

#[test]
fn supports_partial_field_selection() {
    #[derive(Clone, Debug, Default, PartialEq, Eq, Partial)]
    #[bok(partial(only(host, port), derive(Clone, Debug, PartialEq, Eq)))]
    struct SelectedPartial {
        host: String,
        port: u16,
        runtime_id: u64,
    }

    let base = SelectedPartial {
        host: String::from("a"),
        port: 80,
        runtime_id: 99,
    };
    let next = base.with_partial(PartialSelectedPartial {
        host: Some(String::from("b")),
        port: None,
    });
    assert_eq!(next.host, "b");
    assert_eq!(next.port, 80);
    assert_eq!(next.runtime_id, 99);
}

#[test]
#[expect(deprecated, reason = "exercises Partial on a deprecated struct")]
fn compiles_cleanly_for_deprecated_partial_struct() {
    let base = DeprecatedRecord { port: 80 };
    let next = base.with_partial(PartialDeprecatedRecord { port: Some(443) });
    assert_eq!(next.port, 443);
}
