/// How long a test waits on a real thread before calling it hung. A loaded machine can hold a
/// thread off for seconds, so this bound is not a timing budget.
pub(crate) const TEST_HANG_GUARD: std::time::Duration = std::time::Duration::from_secs(60);
