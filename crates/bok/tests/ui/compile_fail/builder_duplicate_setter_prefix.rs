use bok::Builder;

#[derive(Builder)]
#[bok(builder(setter_prefix = "a_", setter_prefix = "b_"))]
struct DuplicateSetterPrefix {
    port: u16,
}

fn main() {}
