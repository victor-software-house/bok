use bok::EnumStr;

#[derive(EnumStr)]
enum BadEnum {
    #[bok(alias = "json")]
    Json,
    Wrapped(u8),
}

fn main() {}
