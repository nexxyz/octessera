use super::RepeatedFailureLog;
use std::time::{Duration, Instant};

#[test]
fn a_failure_repeating_at_every_loop_wake_is_reported_once_a_second() {
    let mut log = RepeatedFailureLog::default();
    let start = Instant::now();
    let reported = (0..2500_u64)
        .filter(|ms| log.due(start + Duration::from_millis(*ms)))
        .map(|ms| ms / 1000)
        .collect::<Vec<_>>();
    assert_eq!(reported, [0, 1, 2]);
}
