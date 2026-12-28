//! Every way to change a scan setting that waits for the bar, and what else can happen before it.

use super::super::bound_behavior_actions::select_layer;
use super::picks::x_binding;
use super::*;

type Edit = fn(&mut NativeRunner);

const AXIS: &str = "layers.0.link.scanAxis";
const DIRECTION: &str = "layers.0.link.scanDirection";
const MODE: &str = "layers.0.link.scanMode";
const SECTIONS: &str = "layers.0.link.scanSections";
const UNIT: &str = "layers.0.link.scanUnit";

fn playing() -> NativeRunner {
    let mut runner = two_scans();
    press_play(&mut runner);
    internal_pulses(&mut runner, 2 * STEP);
    runner
}

fn waits(runner: &NativeRunner) -> bool {
    runner.layers[0].waiting_scan.is_some()
}

fn play_key(runner: &mut NativeRunner) {
    device_input(runner, json!({ "type": "button_s", "pressed": true }));
}

fn turn_aux(runner: &mut NativeRunner) {
    let turn = json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 });
    device_input(runner, turn);
}

fn bind_x(runner: &mut NativeRunner) {
    select_layer(runner, 1);
    grid_tap(runner, 4, 2);
    select_layer(runner, 0);
    runner.layers[1].param_mods.x[0] = Some(x_binding(runner, DIRECTION));
}

fn bind_aux(runner: &mut NativeRunner) {
    runner.aux_bindings[0] = Some(NativeAuxBinding {
        turn_key: Some(DIRECTION.into()),
        press_action: None,
    });
}

fn bind_cc(runner: &mut NativeRunner) {
    runner.test_set_midi_enabled(true);
    map_cc(runner, 0, DIRECTION);
}

fn bind_fader(runner: &mut NativeRunner) {
    press_key(runner, &format!("play.faders.6.target.{DIRECTION}"));
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Faders);
}

fn open_rate_page(runner: &mut NativeRunner) {
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Rate);
}

/// The menu, an Aux, a MIDI CC, a fader, a Rate page press and another layer's X slot all leave
/// the line playing and the change waiting, which the menu row and a save show at once.
#[test]
fn every_way_to_change_a_scan_setting_waits_for_the_bar() {
    let ways: [(&str, &str, Edit, Edit); 6] = [
        ("menu", DIRECTION, |_| {}, |r| turn_row(r, DIRECTION, 1)),
        ("Aux", DIRECTION, bind_aux, turn_aux),
        ("CC", DIRECTION, bind_cc, |r| {
            send_cc(r, 1, 64);
        }),
        ("fader", DIRECTION, bind_fader, |r| grid_tap(r, 6, 7)),
        ("Rate page", UNIT, open_rate_page, |r| {
            held(r, "button_shift", |r| grid_tap(r, 6, 0))
        }),
        ("X slot", DIRECTION, bind_x, |r| {
            internal_pulses(r, 2 * STEP);
        }),
    ];
    for (way, key, bind, edit) in ways {
        let mut runner = two_scans();
        bind(&mut runner);
        press_play(&mut runner);
        internal_pulses(&mut runner, 2 * STEP);
        let before = runner.menu.value_for_key(key);
        edit(&mut runner);
        runner.layers[1].param_mods.x[0] = None;
        runner.catch_up_menu();
        assert!(waits(&runner), "{way}");
        assert_ne!(runner.menu.value_for_key(key), before, "{way}");
        let playing = &runner.layers[0].link;
        assert_eq!(playing.scan_direction, Forward, "{way}");
        assert_eq!(playing.scan_unit, "1/8", "{way}");
        let link = &runner.patch_payload().unwrap()["runtimeConfig"]["layers"][0]["link"];
        let set = runner.layers[0].link_as_set().into_owned();
        assert_eq!(link["scanDirection"], json!(set.scan_direction), "{way}");
        assert_eq!(link["scanUnit"], json!(set.scan_unit), "{way}");
        for step in column(&runner, 0) + 1..PASS {
            assert_eq!(columns(&mut runner, 0, 1), [step], "{way}");
        }
        internal_pulses(&mut runner, STEP);
        assert!(!waits(&runner), "{way}");
        assert_eq!(runner.layers[0].link.scan_direction, set.scan_direction);
        assert_eq!(runner.layers[0].link.scan_unit, set.scan_unit);
        let step = 96 / runner.step_pulses_for_layer(0) as usize;
        let at = match set.scan_direction {
            Forward => step % PASS,
            Reverse => PASS - 1 - step % PASS,
            PingPong => (step % (2 * PASS)).min(2 * PASS - 1 - step % (2 * PASS)),
        };
        assert_eq!(column(&runner, 0), at, "{way}");
        let played = runner.layers[0].engine.interpretation_tick();
        assert_eq!(played, step + 1, "{way}");
    }
}

/// Of several changes before one bar the last counts, all settings land together, and one turned
/// back to what plays leaves nothing to happen on the bar.
#[test]
fn the_last_change_before_the_bar_counts_and_one_turned_back_does_nothing() {
    let mut runner = playing();
    set_direction(&mut runner, PingPong);
    set_direction(&mut runner, Reverse);
    turn_row(&mut runner, "layers.0.link.scanAxis", -1);
    assert_eq!(columns(&mut runner, 0, 5), [3, 4, 5, 6, 7]);
    internal_pulses(&mut runner, STEP);
    let first_row = runner.layers[0].engine.shown_scan_line();
    assert_eq!(first_row.collect::<Vec<_>>(), (56..64).collect::<Vec<_>>());

    let mut runner = playing();
    turn_row(&mut runner, SECTIONS, 1);
    set_direction(&mut runner, Reverse);
    assert!(waits(&runner));
    turn_row(&mut runner, SECTIONS, -1);
    set_direction(&mut runner, Forward);
    assert!(!waits(&runner));
    internal_pulses(&mut runner, 6 * STEP);
    assert_eq!(runner.transport.layer_origins[0], 0);
    assert_eq!(runner.layers[0].engine.interpretation_tick(), 9);
}

/// Change At turned to `step` lets what waits act at once: the line turns round where it is.
#[test]
fn step_lets_a_waiting_change_act_at_once() {
    let mut runner = playing();
    set_direction(&mut runner, Reverse);
    assert_eq!(columns(&mut runner, 0, 1), [3]);
    set_change_at(&mut runner, Step);
    assert!(!waits(&runner));
    assert_eq!(column(&runner, 0), 3);
    assert_eq!(columns(&mut runner, 0, 4), [2, 1, 0, 7]);
}

/// Paused, a change waits for the bar after the layer plays on; stopped it acts at once.
#[test]
fn a_change_while_paused_waits_and_while_stopped_acts_at_once() {
    let mut runner = playing();
    set_direction(&mut runner, Reverse);
    play_key(&mut runner);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
    turn_row(&mut runner, SECTIONS, 1);
    assert_eq!(line(&runner, 0).len(), GRID_HEIGHT);
    play_key(&mut runner);
    assert_eq!(columns(&mut runner, 0, 7), [3, 4, 5, 6, 7, 7, 6]);
    assert!(!waits(&runner));
    assert_eq!(line(&runner, 0).len(), GRID_HEIGHT / 2);

    set_direction(&mut runner, Forward);
    held(&mut runner, "button_shift", play_key);
    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
    assert!(!waits(&runner), "Stop leaves nothing waiting");
    assert_eq!(runner.layers[0].link.scan_direction, Forward);
    set_direction(&mut runner, Reverse);
    assert!(!waits(&runner));
    assert_eq!(runner.layers[0].link.scan_direction, Reverse);
}

/// Restart Scan starts the layer over once, with what waited; a patch load drops it.
#[test]
fn a_restart_scan_and_a_patch_load_leave_nothing_waiting() {
    let mut runner = playing();
    set_direction(&mut runner, Reverse);
    runner.play_live.launch[0].waiting.restart_scan = true;
    internal_pulses(&mut runner, 6 * STEP);
    assert!(!waits(&runner));
    assert_eq!(column(&runner, 0), 7);
    assert_eq!(runner.layers[0].engine.interpretation_tick(), 1);
    assert_eq!(columns(&mut runner, 0, 8), [6, 5, 4, 3, 2, 1, 0, 7]);

    let mut runner = playing();
    let saved = runner.patch_payload().unwrap();
    set_direction(&mut runner, Reverse);
    runner.apply_patch_payload_preserving_device(saved).unwrap();
    assert!(!waits(&runner));
    internal_pulses(&mut runner, 8 * STEP);
    assert_eq!(runner.layers[0].link.scan_direction, Forward);
}

/// Restart Layer keeps the line in time and the change waiting; a picked behavior acts at once
/// with its own scan, and nothing waits after it.
#[test]
fn a_restart_keeps_the_wait_and_a_pick_ends_it() {
    let mut runner = playing();
    set_direction(&mut runner, Reverse);
    shift_back(&mut runner);
    assert!(waits(&runner));
    assert_eq!(columns(&mut runner, 0, 7), [3, 4, 5, 6, 7, 7, 6]);

    let mut runner = playing();
    set_direction(&mut runner, Reverse);
    turn_row(&mut runner, SECTIONS, 1);
    select_behavior(&mut runner, "euclid");
    assert!(!waits(&runner));
    assert_eq!(runner.layers[0].link.scan_direction, Forward);
    assert_eq!(line(&runner, 0).len(), GRID_HEIGHT / 2);
    assert_eq!(columns(&mut runner, 0, 7), [3, 4, 5, 6, 7, 0, 1]);

    let mut runner = playing();
    set_direction(&mut runner, Reverse);
    select_behavior(&mut runner, "life");
    assert!(!waits(&runner));
    assert_eq!(runner.layers[0].link.scan_mode, ScanMode::None);
}

/// A pick over a waiting scan shows the scan it leaves the layer with, also where that is the one
/// that played all along, and turning another menu row afterwards brings nothing back.
#[test]
fn a_pick_over_a_waiting_scan_shows_what_the_layer_plays() {
    let shown = |runner: &mut NativeRunner| {
        runner.catch_up_menu();
        [MODE, AXIS, DIRECTION].map(|key| runner.menu.value_for_key(key))
    };
    let mut runner = playing();
    select_behavior(&mut runner, "life");
    turn_row(&mut runner, MODE, 1);
    assert!(waits(&runner));
    select_behavior(&mut runner, "boids");
    assert_eq!(shown(&mut runner), [Some("none".into()), None, None]);
    turn_row(&mut runner, "layers.0.link.notePreview", 1);
    internal_pulses(&mut runner, 9 * STEP);
    assert!(!waits(&runner));
    assert_eq!(runner.layers[0].link.scan_mode, ScanMode::None);

    let mut runner = playing();
    set_direction(&mut runner, Reverse);
    turn_row(&mut runner, AXIS, -1);
    select_behavior(&mut runner, "euclid");
    let playing = ["scanning", "columns", "forward"].map(|name| Some(name.into()));
    assert_eq!(shown(&mut runner), playing);
    turn_row(&mut runner, "layers.0.link.scanLanes", 1);
    assert!(!waits(&runner));
    let link = &runner.layers[0].link;
    assert_eq!(link.scan_axis, ScanAxis::Columns);
    assert_eq!(link.scan_direction, Forward);
}

/// The menu shows the rows of the Scan Mode that was set while the old one still plays.
#[test]
fn a_waiting_scan_mode_shows_its_rows_while_the_old_one_plays() {
    let mut runner = playing();
    let shows = |runner: &mut NativeRunner| {
        runner.catch_up_menu();
        runner.menu.item_for_key(DIRECTION).is_some()
    };
    turn_row(&mut runner, MODE, -1);
    assert!(!shows(&mut runner));
    assert_eq!(columns(&mut runner, 0, 1), [3], "the scan plays on");
    turn_row(&mut runner, MODE, 1);
    assert!(shows(&mut runner));
    assert!(!waits(&runner), "turned back");

    turn_row(&mut runner, MODE, -1);
    internal_pulses(&mut runner, 5 * STEP);
    assert_eq!(runner.layers[0].link.scan_mode, ScanMode::None);
    turn_row(&mut runner, MODE, 1);
    set_direction(&mut runner, Reverse);
    assert!(line(&runner, 0).is_empty());
    internal_pulses(&mut runner, 8 * STEP);
    assert_eq!(column(&runner, 0), PASS - 1);
}
