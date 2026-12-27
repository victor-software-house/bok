#[bok::builder]
fn connect(host: String, port: u16) -> String {
    format!("{host}:{port}")
}

fn main() {
    let _url = connect()
        .host("first.example.com")
        .host("second.example.com")
        .port(443)
        .call();
}
