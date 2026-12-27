use bok::Partial;

#[derive(Partial)]
#[bok(partial(no_prefix))]
struct BadCollision {
    port: u16,
}

fn main() {}
