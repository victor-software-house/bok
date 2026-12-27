use bok::Getter;

#[derive(Getter)]
#[bok(prefix = "a_", getter(prefix = "b_"))]
struct ConflictingGetterPrefix {
    port: u16,
}

fn main() {}
