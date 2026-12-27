//! Change At, played from the device: at `beat` and `bar` a restart and a picked behavior keep the
//! scan line in time and a change of speed or scan waits; at `step` they start the line or turn it
//! round on the spot, still on the layer's step grid.

use super::audio_restart_persistence::{back, enter_edit, press, turn};
use super::in_place_menu_actions::press_key;
use super::midi_note_in::press_play;
use super::restart_layer::{restart_row, shift_back};
use super::tempo_modulation::{map_cc, send_cc, set_menu_enum, set_menu_number};
use super::*;
use page_turns::{assert_page_turns_at_first_columns_of, turn_two_pages};
use ChangeAt::{Bar, Beat, Step};
use ScanDirection::{Forward, PingPong, Reverse};

mod edits;
mod landing;
mod page_turns;
mod picks;
mod ping_pong;
mod step_rate;

type Restart = fn(&mut NativeRunner);

const STEP: u32 = 12;
const PASS: usize = GRID_WIDTH;

/// Two Sequencers scanning columns at 1/8, one pass a bar: L1 is the one the tests change, L2
/// always runs forward at `bar`.
fn two_scans() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    select_behavior(&mut runner, "sequencer");
    runner.select_layer_behavior(1, "sequencer").unwrap();
    for layer in 2..runner.layers.len() {
        runner.select_layer_behavior(layer, "none").unwrap();
    }
    for layer in 0..2 {
        runner.layers[layer].link.scan_unit = "1/8".into();
    }
    runner.rebuild_menu();
    runner
}

/// Turns the menu row `key` by `delta` and leaves it.
fn turn_row(runner: &mut NativeRunner, key: &str, delta: i32) {
    runner.catch_up_menu();
    enter_edit(runner, key);
    turn(runner, delta);
    press(runner);
}

fn set_change_at(runner: &mut NativeRunner, to: ChangeAt) {
    let place = |at| ChangeAt::ALL.iter().position(|one| *one == at).unwrap() as i32;
    let delta = place(to) - place(runner.layers[0].link_as_set().change_at);
    if delta != 0 {
        turn_row(runner, "layers.0.link.changeAt", delta);
    }
    assert_eq!(runner.layers[0].link_as_set().change_at, to);
}

fn set_direction(runner: &mut NativeRunner, to: ScanDirection) {
    let place = |direction| ScanDirection::ALL.iter().position(|one| *one == direction);
    let from = place(runner.layers[0].link_as_set().scan_direction).unwrap() as i32;
    let delta = place(to).unwrap() as i32 - from;
    if delta != 0 {
        turn_row(runner, "layers.0.link.scanDirection", delta);
    }
    assert_eq!(runner.layers[0].link_as_set().scan_direction, to);
}

fn line(runner: &NativeRunner, layer: usize) -> Vec<usize> {
    runner.layers[layer].engine.shown_scan_line().collect()
}

/// The column `layer`'s line played last.
fn column(runner: &NativeRunner, layer: usize) -> usize {
    line(runner, layer)[0] % GRID_WIDTH
}

/// The columns `layer`'s line plays over the next `steps` steps.
fn columns(runner: &mut NativeRunner, layer: usize, steps: usize) -> Vec<usize> {
    (0..steps)
        .map(|_| {
            internal_pulses(runner, STEP);
            column(runner, layer)
        })
        .collect()
}

fn aux_click(runner: &mut NativeRunner) {
    device_input(runner, json!({ "type": "encoder_press", "id": "aux1" }));
}

fn fader_tile(runner: &mut NativeRunner) {
    held(runner, "button_fn", |runner| grid_tap(runner, 7, 5));
    grid_tap(runner, 7, 7);
    back(runner);
}

fn bind_restart(runner: &mut NativeRunner) {
    press_key(runner, "aux1.click.behavior.restart");
    turn_row(runner, "play.faders.actionCols", 1);
    set_menu_enum(runner, "play.faders.tile.type", "action");
    press_key(runner, "play.faders.tile.action.behavior.restart");
    press_key(runner, "play.faders.tile.map");
    grid_tap(runner, 7, 7);
    back(runner);
}

/// Every way to restart a layer: at `beat` and `bar` the line goes on in time, at `step` it plays
/// its first column on the layer's next step, never between two steps.
#[test]
fn every_restart_follows_change_at_and_stays_on_the_step_grid() {
    let routes: [(&str, Restart); 4] = [
        ("menu row", restart_row),
        ("Shift + Back", shift_back),
        ("Aux click", aux_click),
        ("Faders tile", fader_tile),
    ];
    for (route, restart) in routes {
        for change_at in ChangeAt::ALL {
            let mut runner = two_scans();
            grid_tap(&mut runner, 0, 2);
            bind_restart(&mut runner);
            set_change_at(&mut runner, change_at);
            press_play(&mut runner);
            assert_eq!(columns(&mut runner, 0, 3), [1, 2, 3], "{route}");
            internal_pulses(&mut runner, 5);

            restart(&mut runner);

            let case = format!("{route}, {change_at:?}");
            let early = internal_pulses(&mut runner, STEP - 6);
            assert!(musical_note_ons(&early).is_empty(), "{case}");
            let next = musical_note_ons(&internal_pulses(&mut runner, 1));
            assert_eq!(next.len(), usize::from(change_at == Step), "{case}");
            assert_eq!(
                column(&runner, 0),
                if change_at == Step { 0 } else { 4 },
                "{case}"
            );
            assert_eq!(column(&runner, 1), 4, "{case}: the other layer");
            assert_eq!(runner.transport.layer_ticks[0], 5, "{case}");
        }
    }
}

/// At `step` the line turns round where it is; one that starts to ping-pong keeps the way
/// it was going. The other layer never moves.
#[test]
fn at_step_a_new_scan_dir_turns_the_line_round_on_the_spot() {
    for (from, to, before, after) in [
        (Forward, Reverse, 3, [2, 1, 0, 7]),
        (Reverse, Forward, 4, [5, 6, 7, 0]),
        (Forward, PingPong, 3, [4, 5, 6, 7]),
        (Reverse, PingPong, 4, [3, 2, 1, 0]),
        (PingPong, Forward, 3, [4, 5, 6, 7]),
        (PingPong, Reverse, 3, [2, 1, 0, 7]),
    ] {
        let mut runner = two_scans();
        set_direction(&mut runner, from);
        set_change_at(&mut runner, Step);
        press_play(&mut runner);
        internal_pulses(&mut runner, 3 * STEP);
        assert_eq!(column(&runner, 0), before, "{from:?}");

        set_direction(&mut runner, to);

        assert_eq!(column(&runner, 0), before, "{from:?} to {to:?}");
        assert_eq!(columns(&mut runner, 0, 4), after, "{from:?} to {to:?}");
        assert_eq!(column(&runner, 1), 7);
    }
}

/// Back to `bar` leaves a shifted line running to the next bar, where the line and the page count
/// start over with the bar; `step` moves nothing.
#[test]
fn back_to_bar_puts_the_line_and_the_page_count_in_time_on_the_bar() {
    let mut runner = two_scans();
    turn_two_pages(&mut runner);
    set_change_at(&mut runner, Step);
    press_play(&mut runner);
    internal_pulses(&mut runner, 3 * STEP);
    shift_back(&mut runner);
    assert_eq!(columns(&mut runner, 0, 2), [0, 1]);
    assert_eq!(column(&runner, 1), 5);

    set_change_at(&mut runner, Bar);

    assert_eq!(column(&runner, 0), 1);
    assert_eq!(columns(&mut runner, 0, 4), [2, 3, 0, 1]);
    assert_eq!(column(&runner, 1), 1);
    internal_pulses(&mut runner, 6 * STEP);
    assert_page_turns_at_first_columns_of(&mut runner, 1, "back to bar");
    internal_pulses(&mut runner, 3 * STEP);
    let before = column(&runner, 0);
    set_change_at(&mut runner, Step);
    assert_eq!(column(&runner, 0), before);
    assert_eq!(columns(&mut runner, 0, 1), [(before + 1) % PASS]);
}

/// A behavior picked while playing, on the active layer or another, joins in time, or at `step`
/// starts at its first column; the pick leaves Change At alone.
#[test]
fn a_picked_behavior_joins_the_bar_or_starts_at_its_first_column() {
    for (change_at, next) in [(Bar, [4, 5]), (Beat, [4, 5]), (Step, [0, 1])] {
        for (behavior, active) in [("euclid", 0), ("groove", 1), ("sequencer", 0)] {
            let mut runner = two_scans();
            if behavior == "sequencer" {
                select_behavior(&mut runner, "life");
                turn_row(&mut runner, "layers.0.link.scanMode", 1);
            }
            set_change_at(&mut runner, change_at);
            super::bound_behavior_actions::select_layer(&mut runner, active);
            press_play(&mut runner);
            internal_pulses(&mut runner, 3 * STEP + 4);
            if active == 0 {
                select_behavior(&mut runner, behavior);
            } else {
                runner.select_layer_behavior(0, behavior).unwrap();
            }
            assert_eq!(runner.layers[0].behavior_id, behavior);
            assert_eq!(runner.layers[0].link.change_at, change_at);
            assert_eq!(columns(&mut runner, 0, 2), next, "{behavior} {change_at:?}");
        }
    }
}

/// On an external clock too: at `step` a restart plays the first column on the next step, and back
/// at `bar` the line joins the bar as it comes.
#[test]
fn an_external_clock_keeps_both_settings() {
    let mut runner = two_scans();
    runner.transport.sync_source = SyncSource::External;
    runner.midi.respond_to_start_stop = true;
    runner.test_set_midi_enabled(true);
    let clocks = |runner: &mut NativeRunner, count: u32| {
        for _ in 0..count {
            runner
                .send(HostMessage::MidiRealtimeClock {
                    pulses: 1,
                    arrival: None,
                })
                .unwrap();
        }
    };
    runner.send(HostMessage::MidiRealtimeStart).unwrap();
    clocks(&mut runner, 1 + 3 * STEP);
    assert_eq!(column(&runner, 0), 3);
    shift_back(&mut runner);
    clocks(&mut runner, STEP);
    assert_eq!([column(&runner, 0), column(&runner, 1)], [4, 4]);
    set_change_at(&mut runner, Step);
    shift_back(&mut runner);
    clocks(&mut runner, STEP);
    assert_eq!([column(&runner, 0), column(&runner, 1)], [0, 5]);
    set_change_at(&mut runner, Bar);
    clocks(&mut runner, STEP);
    assert_eq!([column(&runner, 0), column(&runner, 1)], [1, 6]);
    clocks(&mut runner, 2 * STEP);
    assert_eq!([column(&runner, 0), column(&runner, 1)], [0, 0]);
}

/// Pause keeps a shifted line where it is, also one restarted while paused; Play from Stop and a
/// Restart Scan start it in time again.
#[test]
fn a_shifted_line_lasts_through_pause_and_goes_at_play_or_a_restart_scan() {
    let play = |runner: &mut NativeRunner| {
        device_input(runner, json!({ "type": "button_s", "pressed": true }));
    };
    let mut runner = two_scans();
    set_change_at(&mut runner, Step);
    press_play(&mut runner);
    internal_pulses(&mut runner, 3 * STEP);
    shift_back(&mut runner);
    assert_eq!(columns(&mut runner, 0, 2), [0, 1]);
    play(&mut runner);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
    play(&mut runner);
    assert_eq!(columns(&mut runner, 0, 2), [2, 3]);
    assert_eq!(column(&runner, 1), 7);
    play(&mut runner);
    shift_back(&mut runner);
    play(&mut runner);
    assert_eq!(columns(&mut runner, 0, 2), [0, 1]);
    assert_eq!(column(&runner, 1), 1);
    shift_back(&mut runner);
    assert_eq!(columns(&mut runner, 0, 1), [0]);

    for layer in 0..2 {
        runner.play_live.launch[layer].waiting.restart_scan = true;
    }
    internal_pulses(&mut runner, 6 * STEP);
    assert_eq!([column(&runner, 0), column(&runner, 1)], [0, 0]);

    shift_back(&mut runner);
    internal_pulses(&mut runner, 2 * STEP);
    press_play(&mut runner);
    internal_pulses(&mut runner, 2 * STEP);
    assert_eq!([column(&runner, 0), column(&runner, 1)], [2, 2]);
}

/// A patch saves Change At but not where a shifted line stands: loaded, it starts in time.
#[test]
fn a_loaded_patch_keeps_the_setting_and_drops_the_shift() {
    let mut runner = two_scans();
    press_play(&mut runner);
    internal_pulses(&mut runner, 3 * STEP);
    set_change_at(&mut runner, Step);
    shift_back(&mut runner);
    internal_pulses(&mut runner, STEP);
    let saved = runner.patch_payload().unwrap();
    assert_eq!(
        saved["runtimeConfig"]["layers"][0]["link"]["changeAt"],
        "step"
    );
    runner.apply_patch_payload_preserving_device(saved).unwrap();
    assert_eq!(runner.layers[0].link.change_at, Step);
    assert_eq!(
        runner.layers[0].engine.interpretation_tick() as u64,
        runner.transport.layer_ticks[0]
    );
}

/// A setting that starts the world over keeps a shifted line where it is, as it keeps any line.
#[test]
fn a_setting_that_restarts_the_world_keeps_a_shifted_line() {
    let mut runner = two_scans();
    select_behavior(&mut runner, "boids");
    turn_row(&mut runner, "layers.0.link.scanMode", 1);
    set_change_at(&mut runner, Step);
    press_play(&mut runner);
    internal_pulses(&mut runner, 4 * STEP);
    shift_back(&mut runner);
    assert_eq!(columns(&mut runner, 0, 3), [0, 1, 2]);
    let config = runner.layer_behavior_config(0);
    runner.restart_layer_world(0, &config).unwrap();
    assert_eq!(columns(&mut runner, 0, 1), [3]);
}

/// A layer that stops scanning at `step` goes back in time, page count and all, and restarts in
/// time.
#[test]
fn a_layer_that_does_not_scan_keeps_time_at_step_too() {
    let mut runner = two_scans();
    turn_two_pages(&mut runner);
    set_change_at(&mut runner, Step);
    press_play(&mut runner);
    internal_pulses(&mut runner, 3 * STEP);
    shift_back(&mut runner);
    turn_row(&mut runner, "layers.0.link.scanMode", -1);
    let count = |runner: &NativeRunner| {
        runner.serialized_state_for_layer(0).unwrap()["tickCounter"].clone()
    };
    assert_eq!(count(&runner), 4);
    assert_eq!(count(&runner), runner.transport.layer_ticks[0]);
    shift_back(&mut runner);
    assert_eq!(count(&runner), runner.transport.layer_ticks[0]);
    turn_row(&mut runner, "layers.0.link.scanMode", 1);
    assert_eq!(columns(&mut runner, 0, 2), [0, 1], "as a restart starts it");
}

/// A CC turns both menu rows as the menu does: Scan Dir over its three choices, Change At over its
/// three.
#[test]
fn a_cc_turns_scan_dir_and_change_at() {
    let mut runner = two_scans();
    runner.test_set_midi_enabled(true);
    map_cc(&mut runner, 0, "layers.0.link.scanDirection");
    map_cc(&mut runner, 1, "layers.0.link.changeAt");
    press_play(&mut runner);
    internal_pulses(&mut runner, 2 * STEP);
    send_cc(&mut runner, 2, 0);
    assert_eq!(runner.layers[0].link.change_at, Step);
    send_cc(&mut runner, 1, 64);
    assert_eq!(runner.layers[0].link.scan_direction, Reverse);
    assert_eq!(columns(&mut runner, 0, 1), [1], "turned on the spot");
    send_cc(&mut runner, 1, 127);
    assert_eq!(runner.layers[0].link.scan_direction, PingPong);
    send_cc(&mut runner, 2, 127);
    assert_eq!(runner.layers[0].link_as_set().change_at, Bar);
    assert_eq!(columns(&mut runner, 0, 1), [0], "on to the bar");
}
