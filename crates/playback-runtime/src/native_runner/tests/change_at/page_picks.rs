//! A page picked by hand comes in at the layer's Change At, whatever picks it and whatever else
//! waits, and moves nothing but the page.

use super::super::bound_behavior_actions::select_layer;
use super::picks::{default_rates, play_to, pulses, x_binding, Clock, CLOCKS};
use super::*;
use crate::native_runner::launch::LaunchAction;

const PAGE_X: &str = "layers.0.build.sequencer.pageX";
const PAGE_Y: &str = "layers.0.build.sequencer.pageY";
const ADVANCE: &str = "layers.0.build.sequencer.advanceSteps";

/// L1's pages, 4 across and 2 up, on `runner`.
fn paged(mut runner: NativeRunner) -> NativeRunner {
    set_menu_number(&mut runner, "layers.0.build.sequencer.pagesX", 4);
    set_menu_number(&mut runner, "layers.0.build.sequencer.pagesY", 2);
    runner
}

fn playing(at: ChangeAt) -> NativeRunner {
    let mut runner = paged(two_scans());
    set_change_at(&mut runner, at);
    press_play(&mut runner);
    internal_pulses(&mut runner, 27);
    runner
}

fn page(runner: &NativeRunner) -> (usize, usize) {
    runner.layers[0].engine.state().pages().unwrap().playing
}

fn shown(runner: &mut NativeRunner) -> Option<i32> {
    runner.catch_up_menu();
    runner.menu.number_for_key(PAGE_X)
}

fn pick(runner: &mut NativeRunner, page: i32) {
    runner.catch_up_menu();
    set_menu_number(runner, PAGE_X, page);
}

fn play_key(runner: &mut NativeRunner) {
    device_input(runner, json!({ "type": "button_s", "pressed": true }));
}

/// On every clock, scanning or not, the page comes on the step, beat or bar, and the line, the
/// steps and the count run on with an untouched layer's.
#[test]
fn a_picked_page_comes_in_at_change_at_and_moves_nothing_else() {
    for (clock, scan) in CLOCKS
        .into_iter()
        .flat_map(|clock| [ScanMode::None, ScanMode::Scanning].map(|scan| (clock, scan)))
    {
        for (at, lands) in [(Step, 27), (Beat, 48), (Bar, 96)] {
            let mut runner = paged(default_rates(clock, "sequencer", scan));
            let mut untouched = paged(default_rates(clock, "sequencer", scan));
            for one in [&mut runner, &mut untouched] {
                set_change_at(one, at);
                play_to(one, clock, Some(27));
            }
            pick(&mut runner, 3);
            assert_eq!(shown(&mut runner), Some(3));
            let case = format!("{clock:?}, {scan:?}, {at:?}");
            for pulse in 27..200 {
                let expected = if pulse < lands { (1, 1) } else { (3, 1) };
                assert_eq!(page(&runner), expected, "{case}, pulse {pulse}");
                let stands = |one: &NativeRunner| {
                    let count = one.serialized_state_for_layer(0).unwrap()["tickCounter"].clone();
                    let accumulated = one.transport.layer_pulse_accumulators[0];
                    (line(one, 0), count, accumulated)
                };
                assert_eq!(stands(&runner), stands(&untouched), "{case}, pulse {pulse}");
                pulses(&mut runner, clock, 1);
                pulses(&mut untouched, clock, 1);
            }
        }
    }
}

/// The menu, an Aux, a MIDI CC, a fader, the XY page and another layer's X slot.
#[test]
fn every_way_to_pick_a_page_waits_for_the_bar() {
    type Edit = fn(&mut NativeRunner);
    let ways: [(&str, Edit, Edit); 6] = [
        ("menu", |_| {}, |r| turn_row(r, PAGE_X, 1)),
        (
            "Aux",
            |r| {
                r.aux_bindings[0] = Some(NativeAuxBinding {
                    turn_key: Some(PAGE_X.into()),
                    press_action: None,
                });
            },
            |r| {
                let turn = json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 });
                device_input(r, turn);
            },
        ),
        (
            "CC",
            |r| {
                r.test_set_midi_enabled(true);
                map_cc(r, 0, PAGE_X);
            },
            |r| {
                send_cc(r, 1, 64);
            },
        ),
        (
            "fader",
            |r| {
                press_key(r, &format!("play.faders.6.target.{PAGE_X}"));
                r.active_play_mode = ActivePlayMode::Page(PlayMode::Faders);
            },
            |r| grid_tap(r, 6, 7),
        ),
        (
            "XY",
            |r| {
                r.xy.release = "sample-hold".into();
                press_key(r, &format!("xy:x.{PAGE_X}"));
                r.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
            },
            |r| grid_tap(r, 7, 0),
        ),
        (
            "X slot",
            |r| {
                select_layer(r, 1);
                grid_tap(r, 4, 2);
                select_layer(r, 0);
                r.layers[1].param_mods.x[0] = Some(x_binding(r, PAGE_X));
            },
            |r| {
                internal_pulses(r, 2 * STEP);
            },
        ),
    ];
    for (way, bind, edit) in ways {
        let mut runner = paged(two_scans());
        bind(&mut runner);
        press_play(&mut runner);
        internal_pulses(&mut runner, 27);
        edit(&mut runner);
        runner.layers[1].param_mods.x[0] = None;
        let picked = shown(&mut runner).unwrap();
        assert!(picked > 1, "{way}");
        assert_eq!(page(&runner), (1, 1), "{way}");
        let saved = &runner.patch_payload().unwrap()["runtimeConfig"]["layers"][0]["build"];
        assert_eq!(saved["sequencer"]["pageX"], picked, "{way}");
        let left = 95 - runner.transport.current_ppqn_pulse as u32;
        internal_pulses(&mut runner, left);
        assert_eq!(page(&runner), (1, 1), "{way}");
        internal_pulses(&mut runner, 1);
        assert_eq!(page(&runner), (picked as usize, 1), "{way}");
        assert_eq!(column(&runner, 0), 0, "{way}");
    }
}

/// Page X and Page Y picked before one bar come in together, of two picks the last counts, and the
/// page that plays takes a waiting one back.
#[test]
fn the_last_pick_before_the_bar_counts() {
    let mut runner = playing(Bar);
    pick(&mut runner, 4);
    pick(&mut runner, 2);
    set_menu_number(&mut runner, PAGE_Y, 2);
    assert_eq!(runner.layers[0].waiting_page, Some((2, 2)));
    internal_pulses(&mut runner, 96 - 27);
    assert_eq!(page(&runner), (2, 2));

    pick(&mut runner, 3);
    pick(&mut runner, 2);
    assert_eq!(runner.layers[0].waiting_page, None);
    internal_pulses(&mut runner, 96);
    assert_eq!(page(&runner), (2, 2));
}

/// A pick on the step of an Advance turn wins, at the bar and at `step`; the pages turn on from it.
#[test]
fn a_pick_wins_over_an_advance_turn() {
    for at in [Bar, Step] {
        let mut runner = paged(two_scans());
        set_menu_number(&mut runner, ADVANCE, 8);
        set_change_at(&mut runner, at);
        press_play(&mut runner);
        internal_pulses(&mut runner, 90);
        pick(&mut runner, 4);
        internal_pulses(&mut runner, 6);
        assert_eq!(page(&runner), (4, 1), "{at:?}");
        internal_pulses(&mut runner, 95);
        assert_eq!(page(&runner), (4, 1), "{at:?}");
        internal_pulses(&mut runner, 1);
        assert_eq!(page(&runner), (1, 2), "{at:?}");
        turn_row(&mut runner, "layers.0.link.scanSections", 1);
        internal_pulses(&mut runner, 96);
        let expected = if at == Bar { (4, 1) } else { (2, 2) };
        assert_eq!(page(&runner), expected, "{at:?}: the page due");
    }
}

/// A new Scan Dir, or Step Rate, and a page that wait for one bar all come in, and the page stays
/// also with Advance on, where the change alone goes to the page due.
#[test]
fn a_pick_over_a_waiting_scan_or_step_rate_stays() {
    for (scan, key, value, advance) in [
        (
            ScanMode::Scanning,
            "layers.0.link.scanDirection",
            "reverse",
            0,
        ),
        (
            ScanMode::Scanning,
            "layers.0.link.scanDirection",
            "reverse",
            7,
        ),
        (ScanMode::None, "algorithmStep", "1/4", 7),
    ] {
        for pick_first in [false, true] {
            let mut runner = paged(default_rates(Clock::Internal, "sequencer", scan));
            if advance != 0 {
                set_menu_number(&mut runner, ADVANCE, advance);
            }
            press_play(&mut runner);
            internal_pulses(&mut runner, 27);
            if pick_first {
                pick(&mut runner, 4);
            }
            set_menu_enum(&mut runner, key, value);
            if !pick_first {
                pick(&mut runner, 4);
            }
            internal_pulses(&mut runner, 68);
            assert_ne!(page(&runner), (4, 1), "{key}, Advance {advance}");
            internal_pulses(&mut runner, 1);
            assert_eq!(page(&runner), (4, 1), "{key}, Advance {advance}");
            let layer = &runner.layers[0];
            assert!(layer.waiting_scan.is_none() && layer.waiting_step_rate.is_none());
        }
    }
}

/// Stopped a pick acts at once, paused it comes after Play goes on, and on a layer paused or frozen
/// from the Launch page it comes at its bar.
#[test]
fn a_pick_on_a_still_layer() {
    let mut runner = paged(two_scans());
    pick(&mut runner, 2);
    assert_eq!(page(&runner), (2, 1));

    let mut runner = playing(Bar);
    play_key(&mut runner);
    pick(&mut runner, 2);
    assert_eq!(page(&runner), (1, 1));
    play_key(&mut runner);
    internal_pulses(&mut runner, 96 - 27);
    assert_eq!(page(&runner), (2, 1));

    for action in [LaunchAction::Pause, LaunchAction::Freeze] {
        let mut runner = playing(Bar);
        let launch = &mut runner.play_live.launch[0];
        launch.paused = action == LaunchAction::Pause;
        launch.frozen = action == LaunchAction::Freeze;
        pick(&mut runner, 2);
        internal_pulses(&mut runner, 95 - 27);
        assert_eq!(page(&runner), (1, 1), "{action:?}");
        internal_pulses(&mut runner, 1);
        assert_eq!(page(&runner), (2, 1), "{action:?}");
    }
}

/// `step` lets a waiting pick act at once, a launch, Restart Scan and Stop take it along, Restart
/// Layer and Sync Layer leave it waiting, and a behavior pick and a patch load drop it.
#[test]
fn what_ends_a_waiting_pick() {
    type Act = fn(&mut NativeRunner);
    fn launch(runner: &mut NativeRunner, action: LaunchAction) {
        set_menu_enum(runner, "play.launch.launchAt", "step");
        let column = LaunchAction::ALL.iter().position(|one| *one == action);
        runner.active_play_mode = ActivePlayMode::Page(PlayMode::Launch);
        grid_tap(runner, column.unwrap(), 0);
        runner.active_play_mode = ActivePlayMode::None;
        internal_pulses(runner, STEP);
    }
    let acts: [(&str, Act, bool); 7] = [
        ("step", |r| set_change_at(r, Step), true),
        ("launch", |r| launch(r, LaunchAction::Launch), true),
        (
            "Restart Scan",
            |r| launch(r, LaunchAction::RestartScan),
            true,
        ),
        (
            "Stop",
            |r| {
                held(r, "button_shift", |r| {
                    device_input(r, json!({ "type": "button_s", "pressed": true }));
                })
            },
            true,
        ),
        ("resync", |r| r.reset_transport_position(), true),
        ("Restart Layer", shift_back, false),
        ("Sync Layer", |r| launch(r, LaunchAction::Sync), false),
    ];
    for (name, act, lands) in acts {
        let mut runner = playing(Bar);
        pick(&mut runner, 2);
        act(&mut runner);
        assert_eq!(runner.layers[0].waiting_page.is_none(), lands, "{name}");
        assert_eq!(page(&runner).0, if lands { 2 } else { 1 }, "{name}");
        assert_eq!(shown(&mut runner), Some(2), "{name}");
        internal_pulses(&mut runner, 96);
        if name != "Stop" {
            assert_eq!(page(&runner), (2, 1), "{name}");
        }
    }

    let mut runner = playing(Bar);
    pick(&mut runner, 2);
    select_behavior(&mut runner, "life");
    assert_eq!(runner.layers[0].waiting_page, None);

    let mut runner = playing(Bar);
    let saved = runner.patch_payload().unwrap();
    pick(&mut runner, 2);
    let picked = runner.patch_payload().unwrap();
    runner.apply_patch_payload_preserving_device(saved).unwrap();
    assert_eq!(runner.layers[0].waiting_page, None);
    assert_eq!(page(&runner), (1, 1));
    runner
        .apply_patch_payload_preserving_device(picked)
        .unwrap();
    assert_eq!(page(&runner), (2, 1), "saved as set");
}
