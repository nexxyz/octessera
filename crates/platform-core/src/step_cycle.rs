/// Whether steps `at` and `step` fall on the same step of a `cycle`; every step does in one of 0.
pub(crate) fn same_step(at: usize, step: usize, cycle: usize) -> bool {
    at % cycle.max(1) == step % cycle.max(1)
}
