use bok::Getters;

#[derive(Getters)]
struct BadGetters {
    #[bok(copy, ref)]
    port: u16,
}

fn main() {}
