use bok::Builder;

#[derive(Builder)]
struct Endpoint {
    host: String,
    port: u16,
}

fn main() {
    let _endpoint = Endpoint::builder().host("api.example.com").build();
}
