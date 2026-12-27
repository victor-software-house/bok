use bok::Builder;

#[derive(Builder)]
#[bok(const)]
struct BadConst {
    #[bok(into)]
    host: &'static str,
    #[bok(default)]
    retries: u8,
}

fn main() {}
