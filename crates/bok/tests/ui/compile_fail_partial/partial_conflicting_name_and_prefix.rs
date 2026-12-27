use bok::Partial;

#[derive(Partial)]
#[bok(partial(name = "Patch", prefix = "My"))]
struct BadNameConflict {
    host: String,
}

fn main() {}
