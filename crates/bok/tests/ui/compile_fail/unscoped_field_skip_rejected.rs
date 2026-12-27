use bok::Getter;

#[derive(Getter)]
struct UnscopedFieldSkip {
    #[bok(skip)]
    port: u16,
}

fn main() {}
