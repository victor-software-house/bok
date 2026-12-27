use bok::With;

#[derive(With)]
#[bok(with(prefix = ""))]
struct EmptyPrefix {
    port: u16,
}

fn main() {}
