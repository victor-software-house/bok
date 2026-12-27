use std::pin::Pin;
use std::rc::Rc;

use super::{block_on, block_on_local};

#[bok::builder]
const fn const_sum(
    #[bok(start_fn)] base: u32,
    delta: u32,
    #[bok(default = 1_u32)] scale: u32,
) -> u32 {
    (base + delta) * scale
}

const CONST_SUM_RESULT: u32 = const_sum(10).delta(5).scale(2).call();

#[bok::builder(into_future)]
async fn greet_send(#[bok(start_fn)] prefix: String, name: String) -> String {
    format!("{prefix}, {name}!")
}

#[bok::builder(into_future(local))]
#[expect(
    clippy::future_not_send,
    reason = "exercises into_future(local) with a non-Send Rc parameter"
)]
async fn read_local(handle: Rc<u32>, bonus: u32) -> u32 {
    *handle + bonus
}

#[bok::builder]
fn join_impl_traits(
    first: impl AsRef<str>,
    second: Option<impl Into<String>>,
    #[bok(rename = "pair")] (left, right): (u8, u8),
    #[bok(default = 9_u8)] _: u8,
) -> String {
    let tail = second.map_or_default(Into::into);
    format!("{}:{tail}:{left}+{right}", first.as_ref())
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct BoxedTarget {
    amount: u32,
}

#[bok::builder]
impl BoxedTarget {
    #[builder]
    fn consume_boxed(self: Box<Self>, add: u32) -> (Box<Self>, u32) {
        let sum = self.amount + add;
        (self, sum)
    }

    #[builder]
    fn add_pinned(self: Pin<&mut Self>, delta: u32) -> u32 {
        let this = self.get_mut();
        this.amount += delta;
        this.amount
    }
}

trait Greeter {
    fn greet(&self) -> GreeterGreetBuilder<'_>;
}

struct Friendly {
    prefix: &'static str,
}

#[bok::builder]
impl Greeter for Friendly {
    #[builder(builder_name = "GreeterGreetBuilder")]
    fn greet(&self, target: String, excited: bool) -> String {
        if excited {
            format!("{}, {target}!", self.prefix)
        } else {
            format!("{}, {target}.", self.prefix)
        }
    }
}

#[deprecated(since = "0.0.1", note = "use const_sum instead")]
#[bok::builder]
fn deprecated_fn(x: u8) -> u8 {
    x + 1
}

#[test]
fn supports_const_fn_into_future_impl_trait_patterns_receivers_and_trait_impl() {
    assert_eq!(CONST_SUM_RESULT, 30);
    assert_eq!(const_sum(3).delta(4).call(), 7);

    let msg = block_on(async { greet_send("Hello").name("bok").await });
    assert_eq!(msg, "Hello, bok!");

    let local_val = block_on_local(async { read_local().handle(Rc::new(40)).bonus(2).await });
    assert_eq!(local_val, 42);

    let joined = join_impl_traits()
        .first("alpha")
        .second("beta")
        .pair((2, 3))
        .call();
    assert_eq!(joined, "alpha:beta:2+3");

    let boxed = Box::new(BoxedTarget { amount: 10 });
    let (returned_box, sum) = boxed.consume_boxed().add(5).call();
    assert_eq!(sum, 15);
    assert_eq!(returned_box.amount, 10);

    let mut pinned = BoxedTarget { amount: 20 };
    assert_eq!(Pin::new(&mut pinned).add_pinned().delta(7).call(), 27);
    assert_eq!(pinned.amount, 27);

    let friendly = Friendly { prefix: "Hi" };
    assert_eq!(
        friendly.greet().target("world").excited().call(),
        "Hi, world!"
    );
    assert_eq!(
        friendly.greet().target("world").set_excited(false).call(),
        "Hi, world."
    );
}

#[test]
#[expect(
    deprecated,
    reason = "exercises #[bok::builder] on a deprecated free fn"
)]
fn compiles_cleanly_for_deprecated_fn_builder() {
    assert_eq!(deprecated_fn().x(41).call(), 42);
}
