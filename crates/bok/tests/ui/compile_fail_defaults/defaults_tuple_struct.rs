use bok::Defaults;

#[derive(Defaults)]
#[bok(file = "defaults.toml")]
struct TupleDefaults(u16);

fn main() {}
