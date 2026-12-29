use core::{
    future::ready,
    pin::pin,
    task::{Context, Poll, Waker},
};
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicUsize, Ordering},
};

use insta::assert_snapshot;
use rstest::rstest;

pub(super) fn block_on_local<F: Future>(future: F) -> F::Output {
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    let mut pinned = pin!(future);
    loop {
        if let Poll::Ready(output) = pinned.as_mut().poll(&mut cx) {
            return output;
        }
    }
}

pub(crate) fn block_on<F: Future + Send>(future: F) -> F::Output {
    block_on_local(future)
}

#[bok::builder]
#[cfg_attr(all(), inline)]
#[must_use]
fn connect(
    host: String,
    mut port: u16,
    allow_insecure: bool,
    #[bok(default = 3_u8)] retries: u8,
    tag: Option<String>,
    #[bok(iter, default)] headers: BTreeMap<String, String>,
) -> String {
    if allow_insecure && port == 443 {
        port = 80;
    }
    let tag_text = tag.as_deref().unwrap_or("none");
    format!(
        "{host}:{port} insecure={allow_insecure} retries={retries} tag={tag_text} hdrs={}",
        headers.len()
    )
}

#[bok::builder]
fn select_prefix(input: &str, #[bok(default = 4_usize)] limit: usize) -> &str {
    input.get(..limit).unwrap_or(input)
}

#[bok::builder(finish_fn = "send", overwritable)]
async fn fetch_async<'a, T: Clone + Send, const N: usize>(
    label: &'a str,
    #[bok(map = |a: u16, b: u16| (a, b))] ports: (u16, u16),
    #[bok(default)] fixed: [T; N],
) -> (String, (u16, u16), [T; N])
where
    [T; N]: Default,
{
    ready(()).await;
    (label.to_owned(), ports, fixed)
}

#[bok::builder(start_fn = "record_hit", finish_fn = "fire")]
fn record_side_effect(counter: &AtomicUsize, #[bok(default = 1_usize)] delta: usize) {
    counter.fetch_add(delta, Ordering::Relaxed);
}

struct NonDebugClient<T> {
    base_url: String,
    payload: T,
}

#[bok::builder]
impl<T: Clone + Send + Sync> NonDebugClient<T> {
    /// Creates a new client.
    #[builder(finish_fn = "connect")]
    fn new(base_url: String, payload: T) -> Self {
        Self { base_url, payload }
    }

    #[builder]
    fn url(&self, path: &str, #[bok(default = 1_u8)] retries: u8, verbose: bool) -> String {
        format!("{}{path}?r={retries}&v={verbose}", self.base_url)
    }

    #[bok::builder]
    fn base_ref(&self, _ignored: u8) -> &str {
        &self.base_url
    }

    #[builder(overwritable)]
    fn rename_base(&mut self, next: String) {
        self.base_url = next;
    }

    #[builder]
    async fn clone_payload_async(&self, suffix: String) -> (String, T) {
        ready(()).await;
        (format!("{}{suffix}", self.base_url), self.payload.clone())
    }

    #[builder]
    fn decode_default<R: Default>(&self, _label: &str) -> R {
        R::default()
    }

    #[builder]
    fn into_payload(self) -> T {
        self.payload
    }

    fn current_base(&self) -> &str {
        &self.base_url
    }
}

#[rstest]
#[case::defaults(
    false,
    None,
    "api.example.com:443 insecure=false retries=3 tag=none hdrs=0"
)]
#[case::insecure_with_tag(
    true,
    Some("canary"),
    "api.example.com:80 insecure=true retries=3 tag=canary hdrs=0"
)]
fn calls_free_fn_builder_with_flags_defaults_and_maybe_options(
    #[case] insecure: bool,
    #[case] tag: Option<&str>,
    #[case] expected: &str,
) {
    let base = connect().host("api.example.com").port(443).maybe_tag(tag);
    let rendered = if insecure {
        base.allow_insecure().call()
    } else {
        base.without_allow_insecure().call()
    };
    assert_eq!(rendered, expected);
}

#[rstest]
#[case::default_limit(None, "abcd")]
#[case::custom_limit(Some(2), "ab")]
fn supports_elided_lifetimes_on_free_fn(#[case] limit: Option<usize>, #[case] expected: &str) {
    let slice = limit.map_or_else(
        || select_prefix().input("abcdefgh").call(),
        |n| select_prefix().input("abcdefgh").limit(n).call(),
    );
    assert_eq!(slice, expected);
}

#[rstest]
fn supports_async_generics_and_unit_return() {
    let result = block_on(
        fetch_async::<u8, 2>()
            .label("first")
            .label("final")
            .ports(80, 443)
            .send(),
    );
    assert_eq!(result, (String::from("final"), (80, 443), [0, 0]));

    let counter = AtomicUsize::new(0);
    record_hit().counter(&counter).delta(4).fire();
    record_hit().counter(&counter).fire();
    assert_eq!(counter.load(Ordering::Relaxed), 5);
}

#[rstest]
fn supports_inherent_impl_methods_receivers_async_and_debug() {
    let mut client = NonDebugClient::new()
        .base_url("https://api.example.com")
        .payload(42_u32)
        .connect();
    assert_eq!(client.current_base(), "https://api.example.com");

    let pending = client.url().path("/v1/health");
    assert_snapshot!(
        format!("{pending:?}"),
        @r#"NonDebugClientUrlBuilder { self: "<receiver>", path: <set>, retries: <unset>, verbose: <unset> }"#
    );
    assert_eq!(
        pending.verbose().call(),
        "https://api.example.com/v1/health?r=1&v=true"
    );
    assert_eq!(
        client.base_ref()._ignored(0).call(),
        "https://api.example.com"
    );

    client
        .rename_base()
        .next("https://old.example.com")
        .next("https://next.example.com")
        .call();
    assert_eq!(client.current_base(), "https://next.example.com");

    let cloned = block_on(client.clone_payload_async().suffix("/ping").call());
    assert_eq!(cloned, (String::from("https://next.example.com/ping"), 42));

    let decoded: Vec<u8> = client.decode_default()._label("ok").call();
    assert_eq!(decoded, Vec::<u8>::new());
    assert_eq!(client.into_payload().call(), 42);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct S {
    count: u8,
}

trait AssocOutput {
    type Output;
}

impl AssocOutput for S {
    type Output = u16;
}

#[bok::builder]
impl S {
    #[builder]
    #[cfg_attr(all(), inline)]
    fn with_added(&self, delta: u8) -> Self {
        Self {
            count: self.count + delta,
        }
    }

    #[builder]
    fn convert<U: Into<Self>>(&self, other: U) -> <Self as AssocOutput>::Output {
        let converted = other.into();
        u16::from(self.count) + u16::from(converted.count)
    }

    #[cfg(any())]
    #[builder]
    fn disabled_method(&self, missing: NonExistentType) -> NonExistentType {
        missing
    }
}

#[rstest]
fn handles_concrete_type_named_s_self_assoc_where_bounds_and_cfg_attrs() {
    let base = S { count: 10 };
    let next = base.with_added().delta(5).call();
    assert_eq!(next, S { count: 15 });
    assert_eq!(base.convert().other(next).call(), 25);
}

mod parity;
