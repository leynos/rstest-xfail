//! Fresh-consumer canary: use the public API as a new dependant would.

#[rstest_xfail_macros::xfail]
fn expected_to_fail() {}

fn main() {
    expected_to_fail();
}
