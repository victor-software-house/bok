use bok::Getter;

#[derive(Getter)]
#[bok(getter(only(portx)))]
struct TypoSelection {
    port: u16,
}

fn main() {}
