use bok::Getters;

#[derive(Getters)]
#[bok(prefix = "a_", getters(prefix = "b_"))]
struct ConflictingGetterPrefix {
    port: u16,
}

fn main() {}
