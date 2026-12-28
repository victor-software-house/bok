use bok::EnumStr;

#[derive(Clone, Copy, Debug, EnumStr)]
#[bok(serde, no_deserialize)]
enum BadSerdeMix {
    Alpha,
}

fn main() {}
