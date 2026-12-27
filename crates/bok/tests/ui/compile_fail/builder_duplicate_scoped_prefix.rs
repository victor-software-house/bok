use bok::Builder;

#[derive(Builder)]
#[bok(builder(prefix = "a_", prefix = "b_"))]
struct DuplicateScopedPrefix {
    port: u16,
}

fn main() {}
