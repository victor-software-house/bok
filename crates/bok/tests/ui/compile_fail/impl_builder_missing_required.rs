struct Client {
    base_url: String,
}

#[bok::builder]
impl Client {
    #[builder]
    fn url(&self, path: &str, retries: u8) -> String {
        format!("{}{path}?r={retries}", self.base_url)
    }
}

fn main() {
    let client = Client {
        base_url: String::from("https://api.example.com"),
    };
    let _url = client.url().path("/health").call();
}
