use bok::Builder;

#[derive(Builder)]
#[bok(on(String, bogus))]
struct BadOnRule {
    host: String,
}

fn main() {}
