//! Fresh-consumer canary: use the public API as a new dependant would.

/// The attribute under check is applied to this.
#[rstest_xfail_macros::xfail]
fn expected_to_fail() {}

/// Run by the consumer check: compiling and linking the calls is the point.
fn main() {
    expected_to_fail();
}
