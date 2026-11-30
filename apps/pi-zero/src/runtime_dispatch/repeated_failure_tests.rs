use super::RepeatedFailureLog;
use std::time::{Duration, Instant};

#[test]
fn a_failure_repeating_at_every_loop_wake_is_reported_once_a_second() {
    let mut log = RepeatedFailureLog::default();
    let start = Instant::now();
    let reported = (0..2500_u64)
        .filter(|ms| log.due("tick", start + Duration::from_millis(*ms)))
        .map(|ms| ms / 1000)
        .collect::<Vec<_>>();
    assert_eq!(reported, [0, 1, 2]);
}

#[test]
fn a_different_failure_within_the_second_is_still_reported() {
    let mut log = RepeatedFailureLog::default();
    let start = Instant::now();
    assert!(log.due("tick", start));
    assert!(log.due("deferred host work", start + Duration::from_millis(10)));
    assert!(!log.due("tick", start + Duration::from_millis(20)));
}
