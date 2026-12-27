use bok::Builder;

#[derive(Builder)]
struct Session {
    host: String,
    #[bok(builder(skip), default = 7_u32)]
    internal_id: u32,
}

fn main() {
    let _session = Session::builder()
        .host("api.example.com")
        .internal_id(9)
        .build();
}
