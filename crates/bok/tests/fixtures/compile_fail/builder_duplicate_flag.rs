use bok::Builder;

#[derive(Builder)]
struct HttpOptions {
    allow_private_hosts: bool,
}

fn main() {
    let _opts = HttpOptions::builder()
        .allow_private_hosts()
        .without_allow_private_hosts()
        .build();
}
