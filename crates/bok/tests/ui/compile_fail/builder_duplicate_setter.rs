use bok::Builder;

#[derive(Builder)]
struct Endpoint {
    host: String,
    port: u16,
}

fn main() {
    let _endpoint = Endpoint::builder()
        .host("first.example.com")
        .host("second.example.com")
        .port(443)
        .build();
}
