//! Tests macro hygiene with no prelude.

#![no_implicit_prelude]

#[cfg(feature = "defaults-toml")]
use ::bok::Defaults as BokDefaults;
#[cfg(feature = "partial")]
use ::bok::Partial as BokPartial;
use ::bok::{
    Builder as BokBuilder, EnumStr as BokEnumStr, Getter as BokGetter, With as BokWith,
    builder as bok_builder,
};
use ::core::clone::Clone as CoreClone;
use ::core::cmp::{Eq as CoreEq, PartialEq as CorePartialEq};
#[cfg(feature = "partial")]
use ::core::default::Default as CoreDefault;
use ::core::fmt::Debug as CoreDebug;
use ::core::marker::Copy as CoreCopy;
#[cfg(feature = "partial")]
use ::core::option::Option as CoreOption;
use ::core::str::FromStr as CoreFromStr;
use ::core::{assert, assert_eq, option as core_opt, result as core_res};
#[cfg(feature = "partial")]
use ::std::string::String as StdString;
use ::std::{string as std_str, vec as std_vec};

#[expect(
    dead_code,
    reason = "shadows prelude items to prove generated code uses absolute core paths"
)]
mod shadows {
    pub(super) struct Option;
    pub(super) struct Result;
    pub(super) struct Vec;
    pub(super) struct String;
    pub(super) struct Box;
    pub(super) struct PhantomShadow;

    pub(super) trait Clone {}
    pub(super) trait Copy {}
    pub(super) trait Debug {}
    pub(super) trait Default {}
    pub(super) trait Into {}
    pub(super) trait From {}
    pub(super) trait TryFrom {}
    pub(super) trait TryInto {}
    pub(super) trait FromStr {}
    pub(super) trait Display {}
    pub(super) trait AsRef {}
    pub(super) trait PartialEq {}
    pub(super) trait Eq {}
    pub(super) trait FromIterator {}
    pub(super) trait IntoIterator {}
    pub(super) trait Iterator {}
    pub(super) trait Deref {}
}

#[expect(
    unused_imports,
    reason = "brings shadowing items into scope for macro expansion"
)]
use self::shadows::{
    AsRef, Box, Clone, Copy, Debug, Default, Deref, Display, Eq, From, FromIterator, FromStr, Into,
    IntoIterator, Iterator, Option, PartialEq, PhantomShadow as PhantomData, Result, String,
    TryFrom, TryInto, Vec,
};

#[derive(CoreClone, CoreDebug, CorePartialEq, CoreEq, BokBuilder, BokWith, BokGetter)]
#[bok(
    builder(derive(Clone, Debug, PartialEq, Eq), getter),
    with(prefix = "set_")
)]
struct HygieneRecord<'a> {
    #[bok(start_fn)]
    id: u32,
    host: std_str::String,
    tag: core_opt::Option<&'a str>,
    active: bool,
    #[bok(default = 3_u8)]
    retries: u8,
    #[bok(iter, default)]
    labels: std_vec::Vec<std_str::String>,
}

#[derive(CoreClone, CoreCopy, CoreDebug, CorePartialEq, CoreEq, BokEnumStr)]
#[bok(case_insensitive, trim, serde)]
enum HygieneSignal {
    #[bok(aliases("ok", "up"))]
    Ready,
    Stopped,
}

#[bok_builder]
fn hygiene_connect(#[bok(start_fn)] host: &str, port: u16, tls: bool) -> (u16, bool) {
    let _ = host;
    (port, tls)
}

#[cfg(feature = "defaults-toml")]
#[derive(CoreClone, CoreCopy, CoreDebug, CorePartialEq, BokDefaults)]
#[bok(
    file = "tests/fixtures/defaults.toml",
    section = "service",
    allow_unknown,
    const
)]
struct HygieneDefaults {
    name: &'static str,
    port: u16,
    enabled: bool,
}

#[cfg(feature = "partial")]
#[derive(CoreClone, CoreDebug, CorePartialEq, CoreEq, BokPartial)]
struct HygienePartial {
    host: std_str::String,
    tag: core_opt::Option<u16>,
}

#[test]
fn expands_all_macros_cleanly_under_no_implicit_prelude_and_shadowing() {
    let builder = HygieneRecord::builder(7)
        .host("edge.example.com")
        .tag("canary")
        .active()
        .labels(["a", "b"]);
    assert_eq!(builder.get_id(), 7);
    let cloned = CoreClone::clone(&builder);
    assert_eq!(builder, cloned);

    let record = builder.build();
    assert_eq!(record.host(), "edge.example.com");
    assert_eq!(record.tag(), core_opt::Option::Some("canary"));
    assert!(record.active());
    assert_eq!(record.retries(), 3);
    assert_eq!(record.labels(), &["a", "b"]);

    let updated = record.set_retries(9);
    assert_eq!(updated.retries(), 9);

    assert_eq!(
        <HygieneSignal as CoreFromStr>::from_str(" OK "),
        core_res::Result::Ok(HygieneSignal::Ready)
    );
    assert_eq!(HygieneSignal::Stopped.as_str(), "stopped");

    let (port, tls) = hygiene_connect("edge").port(443).tls().call();
    assert_eq!(port, 443);
    assert!(tls);

    #[cfg(feature = "defaults-toml")]
    {
        const {
            assert!(HygieneDefaults::DEFAULTS.enabled);
        }
        assert_eq!(HygieneDefaults::DEFAULTS.name, "bok-service");
        assert_eq!(HygieneDefaults::DEFAULTS.port, 8080);
    }

    #[cfg(feature = "partial")]
    {
        let mut base = HygienePartial {
            host: StdString::new(),
            tag: CoreOption::None,
        };
        let mut patch = <PartialHygienePartial as CoreDefault>::default();
        assert!(patch.is_empty());
        patch.tag = CoreOption::Some(42);
        base.apply_partial(patch);
        assert_eq!(base.tag, CoreOption::Some(42));
    }
}
