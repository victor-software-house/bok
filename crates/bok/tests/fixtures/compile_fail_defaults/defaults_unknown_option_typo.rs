use bok::Defaults;

#[derive(Defaults)]
#[bok(file = "defaults.toml", sectoin = "service")]
struct TypoOption {
    port: u16,
}

fn main() {}
