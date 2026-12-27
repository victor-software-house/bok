#[bok::builder]
fn connect(host: String, port: u16) -> String {
    format!("{host}:{port}")
}

fn main() {
    let _url = connect().host("api.example.com").call();
}
