//! Fresh-consumer canary: use the public API as a new dependant would.

// The crate exposes no public items yet: linking it is the whole check.
use rstest_xfail_core as _;

/// Run by the consumer check: compiling and linking the calls is the point.
fn main() {}
