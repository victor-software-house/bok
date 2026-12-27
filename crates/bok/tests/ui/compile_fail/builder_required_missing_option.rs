use bok::Builder;

#[derive(Builder)]
struct TracedCall {
    host: String,
    #[bok(required)]
    trace_id: Option<String>,
}

fn main() {
    let _call = TracedCall::builder().host("api.example.com").build();
}
