//! Edge-case tests for generics, bounds, empty items, and `default` code.

use core::future::ready;
use core::num::ParseIntError;
use core::panic::Location;
use core::str::FromStr;

#[cfg(feature = "getters")]
use bok::Getters;
#[cfg(feature = "with")]
use bok::With;
use bok::{Builder, EnumStr};
use insta::assert_snapshot;

use crate::fn_builder::block_on;

#[derive(Builder)]
struct UnsizedRef<'a, T: ?Sized> {
    target: &'a T,
    tag: u8,
}

#[cfg(feature = "getters")]
#[derive(Getters)]
struct UnsizedView<'a, T: ?Sized> {
    target: &'a T,
}

#[bok::builder]
fn measure_unsized<T: ?Sized + AsRef<str>>(val: &T, bias: usize) -> usize {
    val.as_ref().len() + bias
}

#[derive(Clone, Debug, PartialEq, Eq, Builder)]
struct DefaultedGeneric<T = String> {
    payload: T,
    count: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Builder)]
struct TaggedConst<const N: usize> {
    label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Builder)]
struct OutlivesPair<'a: 'b, 'b> {
    long: &'a str,
    short: &'b str,
}

#[derive(Builder)]
struct HookRunner {
    transform: for<'a> fn(&'a str) -> usize,
    label: String,
}

#[bok::builder]
#[track_caller]
fn capture_caller_line(tag: &str) -> (&str, u32) {
    (tag, Location::caller().line())
}

#[bok::builder]
unsafe fn add_unchecked(lhs: u32, rhs: u32) -> u32 {
    lhs + rhs
}

#[derive(Clone, Debug, PartialEq, Eq, Builder)]
#[cfg_attr(feature = "with", derive(With))]
#[cfg_attr(feature = "getters", derive(Getters))]
struct EmptyRecord {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumStr)]
enum NeverSignal {}

#[derive(Clone, Debug, PartialEq, Eq, Builder)]
struct WideConfig {
    f01: String,
    f02: u16,
    f03: bool,
    f04: Option<String>,
    #[bok(default = 5_u8)]
    f05: u8,
    f06: u32,
    f07: String,
    f08: u8,
    f09: Option<u16>,
    #[bok(default = 10_u16)]
    f10: u16,
    f11: String,
    f12: u8,
    f13: bool,
    f14: Option<String>,
    #[bok(default = 15_u32)]
    f15: u32,
    f16: u64,
    f17: String,
    f18: u16,
    f19: Option<u32>,
    #[bok(default = 20_u8)]
    f20: u8,
    f21: String,
    f22: u16,
    f23: bool,
    f24: Option<String>,
    #[bok(iter_into, default)]
    f25: Vec<String>,
}

struct MultiHost {
    fallback_port: u16,
}

#[bok::builder]
impl MultiHost {
    #[builder]
    fn connect(&self, host: &str, #[bok(default = self.fallback_port)] port: u16) -> String {
        format!("{host}:{port}")
    }
}

#[bok::builder]
impl MultiHost {
    #[builder]
    fn ping(&self, target: &str) -> String {
        format!("ping:{target}:{}", self.fallback_port)
    }
}

struct BorrowedClient<'a> {
    prefix: &'a str,
}

#[bok::builder]
impl BorrowedClient<'_> {
    #[builder]
    fn describe(&self, suffix: &str) -> String {
        format!("{}:{suffix}", self.prefix)
    }
}

#[bok::builder]
fn split_segments<'a>(text: &'a str, sep: char) -> impl Iterator<Item = &'a str> {
    text.split(sep)
}

async fn default_async_port() -> u16 {
    ready(8443).await
}

#[bok::builder]
async fn async_with_await_default(
    host: String,
    #[bok(default = default_async_port().await)] port: u16,
) -> String {
    format!("{host}:{port}")
}

fn parse_fallback_port() -> Result<u16, ParseIntError> {
    "9090".parse()
}

#[bok::builder]
fn fallible_with_try_default(
    host: String,
    #[bok(default = parse_fallback_port()?)] port: u16,
) -> Result<String, ParseIntError> {
    Ok(format!("{host}:{port}"))
}

#[derive(Clone, Debug, PartialEq, Eq, Builder)]
#[bok(derive(Clone, Debug, PartialEq, Eq))]
struct GenericDerived<T> {
    #[cfg(feature = "builder")]
    first: u8,
    val: T,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Builder)]
#[bok(const)]
struct GenericConst<T: Copy> {
    val: T,
}

#[derive(Debug, PartialEq, Eq, Builder)]
struct DirectStorageCollision {
    #[bok(field)]
    __bok_field_foo: u8,
    foo: u8,
}

const CONST_PAIR: GenericConst<(u16, u16)> = GenericConst::builder().val((80, 443)).build();

#[test]
fn supports_unsized_default_generics_const_outlives_and_hrtb() {
    let unsized_built = UnsizedRef::builder().target("hello").tag(3).build();
    assert_eq!(unsized_built.target, "hello");
    assert_eq!(unsized_built.tag, 3);

    #[cfg(feature = "getters")]
    {
        let view = UnsizedView { target: "slice" };
        assert_eq!(view.target(), "slice");
    }

    assert_eq!(measure_unsized().val("rust").bias(2).call(), 6);

    let defaulted: DefaultedGeneric = DefaultedGeneric::builder()
        .payload(String::from("ok"))
        .count(1)
        .build();
    assert_eq!(defaulted.payload, "ok");
    assert_eq!(defaulted.count, 1);

    let tagged = TaggedConst::<16>::builder().label("const-tag").build();
    assert_eq!(tagged.label, "const-tag");

    let pair = OutlivesPair::builder().long("outer").short("inner").build();
    assert_eq!(pair.long, "outer");
    assert_eq!(pair.short, "inner");

    let runner = HookRunner::builder()
        .transform(str::len)
        .label("measure")
        .build();
    assert_eq!((runner.transform)(&runner.label), 7);
}

#[test]
fn supports_track_caller_unsafe_fn_empty_struct_and_zero_variant_enum() {
    const EMPTY_NAMES: &[&str] = &[];
    let expected_line = line!() + 1;
    let (tag, seen_line) = capture_caller_line().tag("loc").call();
    assert_eq!(tag, "loc");
    assert_eq!(seen_line, expected_line);

    #[expect(
        unsafe_code,
        reason = "calls test unsafe builder fn with no unsafe preconditions"
    )]
    // Safety: `add_unchecked` only adds two small integers.
    let total = unsafe { add_unchecked().lhs(19).rhs(23).call() };
    assert_eq!(total, 42);

    let empty = EmptyRecord::builder().build();
    assert_eq!(empty, EmptyRecord {});
    assert_eq!(empty.to_builder().build(), EmptyRecord {});

    assert_eq!(NeverSignal::VARIANTS, &[]);
    assert_eq!(NeverSignal::NAMES, EMPTY_NAMES);
    assert_eq!(NeverSignal::ALL_NAMES, EMPTY_NAMES);
    assert_eq!(NeverSignal::parse_str("anything"), None);
    let err = NeverSignal::from_str("anything").expect_err("empty enum rejects all inputs");
    assert_eq!(err.enum_name(), "NeverSignal");
}

#[test]
fn handles_twenty_five_fields_multiple_impls_elided_impl_rpit_and_default_exprs() {
    let wide = WideConfig::builder()
        .f01("a")
        .f02(2)
        .f03()
        .f04("opt4")
        .f06(6)
        .f07("g")
        .f08(8)
        .f09(9)
        .f11("k")
        .f12(12)
        .f13()
        .f16(16)
        .f17("q")
        .f18(18)
        .f21("u")
        .f22(22)
        .f25(["x", "y"])
        .build();
    assert_eq!(wide.f01, "a");
    assert_eq!(wide.f05, 5);
    assert_eq!(wide.f10, 10);
    assert_eq!(wide.f15, 15);
    assert_eq!(wide.f20, 20);
    assert_eq!(wide.f25, vec!["x", "y"]);

    let rebuilt = wide.to_builder().f02(202).f20(99).build();
    assert_eq!(rebuilt.f02, 202);
    assert_eq!(rebuilt.f20, 99);

    let host = MultiHost {
        fallback_port: 8080,
    };
    assert_eq!(host.connect().host("api").call(), "api:8080");
    assert_eq!(host.connect().host("api").port(443).call(), "api:443");
    assert_eq!(host.ping().target("db").call(), "ping:db:8080");

    let client = BorrowedClient { prefix: "v2" };
    assert_eq!(client.describe().suffix("users").call(), "v2:users");

    let parts: Vec<&str> = split_segments().text("a,b,c").sep(',').call().collect();
    assert_eq!(parts, vec!["a", "b", "c"]);

    let awaited = block_on(async { async_with_await_default().host("edge").call().await });
    assert_eq!(awaited, "edge:8443");

    let fallible = fallible_with_try_default()
        .host("edge")
        .call()
        .expect("default parses cleanly");
    assert_eq!(fallible, "edge:9090");

    let unset_generic = GenericDerived::<String>::builder().first(1);
    let set_generic = unset_generic.clone().val(String::from("hi"));
    assert_eq!(set_generic, set_generic.clone());
    assert_snapshot!(
        format!("{unset_generic:?}"),
        @"GenericDerivedBuilder { first: 1, val: <unset> }"
    );
    assert_snapshot!(
        format!("{set_generic:?}"),
        @r#"GenericDerivedBuilder { first: 1, val: "hi" }"#
    );

    assert_eq!(CONST_PAIR.val, (80, 443));

    let no_clash = DirectStorageCollision::builder().foo(7).build();
    assert_eq!(no_clash.__bok_field_foo, 0);
    assert_eq!(no_clash.foo, 7);
}
