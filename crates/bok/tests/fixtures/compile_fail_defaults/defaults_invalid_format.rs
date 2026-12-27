use bok::Defaults;

#[derive(Defaults)]
#[bok(file = "defaults.toml", format = "xml")]
struct InvalidFormat {
    port: u16,
}

fn main() {}
