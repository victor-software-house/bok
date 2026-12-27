use bok::Partial;

#[derive(Partial)]
struct Child {
    port: u16,
}

#[derive(Partial)]
struct BadNestedOption {
    #[bok(partial(nested))]
    child: Option<Child>,
}

fn main() {}
