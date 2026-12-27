use bok::Builder;

#[derive(Builder)]
#[bok(default_impl)]
struct MissingDefault {
    host: String,
    #[bok(default = 80_u16)]
    port: u16,
}

fn main() {}
