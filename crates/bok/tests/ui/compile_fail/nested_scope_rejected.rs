use bok::With;

#[derive(With)]
#[bok(with(getter(mut)))]
struct NestedScopeRejected {
    port: u16,
}

fn main() {}
