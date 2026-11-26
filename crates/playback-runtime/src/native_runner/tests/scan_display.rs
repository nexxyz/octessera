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

fn pulse(runner: &mut NativeRunner, pulses: u32) {
    runner
        .send(HostMessage::TransportPulseStep {
            pulses,
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        })
        .unwrap();
}

/// Play sounds column 0 and shows it; each step shows the column it sounded, and a Scan Dir flip
/// keeps the line on the column it last sounded before it steps back.
#[test]
fn the_shown_scan_line_is_the_column_that_just_sounded() {
    let mut runner = scan_runner("hold", &[]);
    runner.transport.transport = RuntimeTransportState::Stopped;
    runner.test_set_midi_enabled(true);
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    assert_eq!(shown_columns(&runner), [0]);
    let step = runner.step_pulses_for_layer(0);
    pulse(&mut runner, step);
    pulse(&mut runner, step);
    assert_eq!(shown_columns(&runner), [2]);
    runner.menu.rebuild(runner.menu_config());
    runner
        .edit_menu_key("layers.0.link.scanDirection", 1)
        .unwrap();
    assert_eq!(shown_columns(&runner), [2]);
    pulse(&mut runner, step);
    assert_eq!(shown_columns(&runner), [1]);
}
