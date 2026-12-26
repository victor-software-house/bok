use trybuild::TestCases;

#[test]
fn builder_typestate_rejects_invalid_calls_at_compile_time() {
    let cases = TestCases::new();
    cases.compile_fail("tests/fixtures/compile_fail/*.rs");
}
