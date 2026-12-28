use rstest::rstest;
use trybuild::TestCases;

#[rstest]
fn derives_and_typestate_reject_invalid_usage_at_compile_time() {
    let cases = TestCases::new();
    cases.compile_fail("tests/ui/compile_fail/*.rs");
    #[cfg(feature = "defaults-toml")]
    cases.compile_fail("tests/ui/compile_fail_defaults/*.rs");
    #[cfg(feature = "partial")]
    cases.compile_fail("tests/ui/compile_fail_partial/*.rs");
}
