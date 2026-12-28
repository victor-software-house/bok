use bok::EnumStr;

#[derive(Clone, Copy, Debug, EnumStr)]
enum BadEmptyAliases {
    #[bok(aliases())]
    Alpha,
}

fn main() {}
