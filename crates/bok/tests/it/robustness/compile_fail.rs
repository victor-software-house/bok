use trybuild::TestCases;

#[test]
fn derives_and_typestate_reject_invalid_usage_at_compile_time() {
    let cases = TestCases::new();
    cases.compile_fail("tests/fixtures/compile_fail/*.rs");
    #[cfg(feature = "defaults-toml")]
    cases.compile_fail("tests/fixtures/compile_fail_defaults/*.rs");
}
