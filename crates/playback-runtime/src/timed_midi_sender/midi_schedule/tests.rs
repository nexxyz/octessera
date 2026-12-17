use super::*;
use std::time::Duration;

const FAR: Duration = Duration::from_secs(3600);

#[test]
fn schedule_releases_messages_in_time_then_arrival_order() {
    let origin = Instant::now();
    let mut schedule = MidiSchedule::default();
    schedule.push(origin + Duration::from_millis(2), vec![2]);
    schedule.push(origin + Duration::from_millis(1), vec![1]);
    schedule.push(origin + Duration::from_millis(2), vec![3]);

    assert_eq!(schedule.pop_due(origin), None);
    assert_eq!(schedule.next_due(), Some(origin + Duration::from_millis(1)));
    let later = origin + Duration::from_millis(2);
    let released: Vec<_> = std::iter::from_fn(|| schedule.pop_due(later)).collect();
    assert_eq!(released, vec![vec![1], vec![2], vec![3]]);
}

#[test]
fn schedule_flush_keeps_only_note_offs_in_time_order() {
    let origin = Instant::now();
    let mut schedule = MidiSchedule::default();
    schedule.push(origin + Duration::from_millis(3), vec![0x80, 62, 0]);
    schedule.push(origin + Duration::from_millis(1), vec![0x90, 64, 100]);
    schedule.push(origin + Duration::from_millis(2), vec![0x91, 60, 0]);
    schedule.push(origin + Duration::from_millis(2), vec![0xF8]);
    schedule.push(origin + Duration::from_millis(2), vec![0xB0, 1, 64]);

    assert_eq!(
        schedule.take_note_offs(),
        vec![vec![0x91, 60, 0], vec![0x80, 62, 0]]
    );
    assert_eq!(schedule.next_due(), None);
}

#[test]
fn flush_keeps_a_note_on_whose_note_no_waiting_note_off_ends() {
    let origin = Instant::now();
    let mut schedule = MidiSchedule::default();
    schedule.push(origin + Duration::from_millis(1), vec![0x90, 60, 100]);
    schedule.push(origin + Duration::from_millis(1), vec![0x80, 60, 0]);
    schedule.push(origin + Duration::from_millis(2), vec![0x90, 64, 100]);
    schedule.push(origin + Duration::from_millis(2), vec![0x91, 60, 100]);

    assert_eq!(schedule.flush(), vec![vec![0x80, 60, 0]]);
    let kept: Vec<_> = std::iter::from_fn(|| schedule.pop_due(origin + FAR)).collect();
    assert_eq!(kept, vec![vec![0x90, 64, 100], vec![0x91, 60, 100]]);
}
