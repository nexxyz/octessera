//! The scan line the grid shows is the one that just sounded.

use super::scan_events::scan_runner;
use super::*;

/// The columns the dim white scan line covers on an empty grid.
fn shown_columns(runner: &mut NativeRunner) -> Vec<usize> {
    runner.catch_up_menu();
    let tiles = led_tiles(&runner.snapshot().unwrap());
    (0..GRID_WIDTH)
        .filter(|x| tiles[display_index(*x, 3)]["b"].as_u64().unwrap() > 0)
        .collect()
}

/// Play sounds column 0 and shows it; each step shows the column it sounded. A Scan Dir flip in the
/// menu goes on at the next step where the line would be in reverse; one on the Launch page turns it
/// round at Launch At, where it shows the column it read last once more.
#[test]
fn the_shown_scan_line_is_the_column_that_just_sounded() {
    for (launch_at, next, on_the_bar) in [
        (None, 4, 7),
        (Some(LaunchAt::Step), 2, 5),
        (Some(LaunchAt::Bar), 3, 7),
    ] {
        assert_shown_line_after_a_flip(launch_at, next, on_the_bar);
    }
}

fn assert_shown_line_after_a_flip(launch_at: Option<LaunchAt>, next: usize, on_the_bar: usize) {
    let mut runner = scan_runner("hold", &[]);
    runner.transport.transport = RuntimeTransportState::Stopped;
    runner.test_set_midi_enabled(true);
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    assert_eq!(shown_columns(&mut runner), [0]);
    let step = runner.step_pulses_for_layer(0);
    internal_pulses(&mut runner, step);
    internal_pulses(&mut runner, step);
    assert_eq!(shown_columns(&mut runner), [2]);
    runner.rebuild_menu();
    if let Some(launch_at) = launch_at {
        runner.launch_at = launch_at;
        runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
        grid_tap(&mut runner, 6, 0);
        runner.active_play_mode = ActivePlayMode::None;
    } else {
        runner
            .edit_menu_key("layers.0.link.scanDirection", 1)
            .unwrap();
    }
    // An edit puts the line in time at once, a press on the Launch page turns it when it comes.
    let shown = if launch_at.is_some() { 2 } else { 5 };
    assert_eq!(shown_columns(&mut runner), [shown]);
    internal_pulses(&mut runner, step);
    assert_eq!(shown_columns(&mut runner), [next]);
    let bar = crate::timing_units::BAR_PULSES as u32;
    internal_pulses(&mut runner, bar - 3 * step);
    assert_eq!(shown_columns(&mut runner), [on_the_bar]);
}
