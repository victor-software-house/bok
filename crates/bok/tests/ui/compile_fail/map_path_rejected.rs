use bok::Builder;

#[derive(Builder)]
struct MapPathRejected {
    #[bok(map = FromStr::from_str)]
    port: u16,
}

fn main() {}
