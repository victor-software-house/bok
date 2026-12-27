use bok::With;

#[derive(With)]
struct BadWith {
    #[bok(into, exact)]
    host: String,
    #[bok(flag, bool_param)]
    tls: bool,
}

fn main() {}
