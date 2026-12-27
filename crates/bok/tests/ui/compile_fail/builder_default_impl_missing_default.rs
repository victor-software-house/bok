use bok::Builder;

#[derive(Builder)]
#[bok(default)]
struct MissingDefault {
    host: String,
    #[bok(default = 80_u16)]
    port: u16,
}

fn main() {}
