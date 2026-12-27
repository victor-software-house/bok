use bok::Builder;

#[derive(Builder)]
struct BadStartFn {
    #[bok(start_fn, default = 1_u8)]
    port: u8,
}

fn main() {}
