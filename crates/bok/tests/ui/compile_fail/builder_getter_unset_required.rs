use bok::Builder;

#[derive(Builder)]
#[bok(builder(getter))]
struct Endpoint {
    host: String,
    port: u16,
}

fn main() {
    let builder = Endpoint::builder().port(443);
    let _host = builder.get_host();
}
