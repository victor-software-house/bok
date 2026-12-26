use bok::Builder;

#[derive(Builder)]
struct Endpoint {
    host: String,
    port: u16,
}

fn main() {
    let base = Endpoint::builder().host("a.example.com").port(80).build();
    let _updated = base
        .to_builder()
        .host("b.example.com")
        .host("c.example.com")
        .build();
}
