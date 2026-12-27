use bok::With;

#[derive(With)]
#[bok(with(getters(mut)))]
struct NestedScopeRejected {
    port: u16,
}

fn main() {}
