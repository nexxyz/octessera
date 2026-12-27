//! The scan line the grid shows is the one that just sounded.

use super::scan_events::scan_runner;
use super::*;

/// The columns the dim white scan line covers on an empty grid.
fn shown_columns(runner: &NativeRunner) -> Vec<usize> {
    let tiles = led_tiles(&runner.snapshot().unwrap());
    (0..GRID_WIDTH)
        .filter(|x| tiles[display_index(*x, 3)]["b"].as_u64().unwrap() > 0)
        .collect()
}

/// Play sounds column 0 and shows it; each step shows the column it sounded. With Change At at
/// `bar` a Scan Dir flip leaves the line running to the bar, where it starts at the other end; at
/// `step` the line steps back from the column it last sounded.
#[test]
fn the_shown_scan_line_is_the_column_that_just_sounded() {
    for (change_at, next, on_the_bar) in [(ChangeAt::Bar, 3, 7), (ChangeAt::Step, 1, 4)] {
        assert_shown_line_after_a_flip(change_at, next, on_the_bar);
    }
}

fn assert_shown_line_after_a_flip(change_at: ChangeAt, next: usize, on_the_bar: usize) {
    let mut runner = scan_runner("hold", &[]);
    runner.layers[0].link.change_at = change_at;
    runner.transport.transport = RuntimeTransportState::Stopped;
    runner.test_set_midi_enabled(true);
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    assert_eq!(shown_columns(&runner), [0]);
    let step = runner.step_pulses_for_layer(0);
    internal_pulses(&mut runner, step);
    internal_pulses(&mut runner, step);
    assert_eq!(shown_columns(&runner), [2]);
    runner.rebuild_menu();
    runner
        .edit_menu_key("layers.0.link.scanDirection", 1)
        .unwrap();
    assert_eq!(shown_columns(&runner), [2]);
    internal_pulses(&mut runner, step);
    assert_eq!(shown_columns(&runner), [next]);
    let bar = crate::timing_units::BAR_PULSES as u32;
    internal_pulses(&mut runner, bar - 3 * step);
    assert_eq!(shown_columns(&runner), [on_the_bar]);
}
