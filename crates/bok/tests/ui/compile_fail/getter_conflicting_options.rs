use bok::Getter;

#[derive(Getter)]
struct BadGetter {
    #[bok(copy, ref)]
    port: u16,
}

fn main() {}
