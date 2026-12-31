//! A page picked by hand comes in at Launch At, whatever picks it and whatever else waits, and moves
//! nothing but the page.

use super::bound_behavior_actions::select_layer;
use super::in_place_menu_actions::{confirm_key, press_key};
use super::midi_note_in::press_play;
use super::restart_layer::shift_back;
use super::tempo_modulation::{map_cc, send_cc, set_menu_enum, set_menu_number};
use super::two_scans::*;
use super::*;
use crate::native_runner::launch::LaunchAction;
use LaunchAt::{Bar, Beat, Step};

const PAGE_X: &str = "layers.0.build.sequencer.pageX";
const PAGES_X: &str = "layers.0.build.sequencer.pagesX";
const PAGE_Y: &str = "layers.0.build.sequencer.pageY";
const ADVANCE: &str = "layers.0.build.sequencer.advanceSteps";

/// L1's pages, 4 across and 2 up, on `runner`.
fn paged(mut runner: NativeRunner) -> NativeRunner {
    set_menu_number(&mut runner, PAGES_X, 4);
    set_menu_number(&mut runner, "layers.0.build.sequencer.pagesY", 2);
    runner
}

fn set_launch_at(runner: &mut NativeRunner, to: LaunchAt) {
    runner.catch_up_menu();
    set_menu_enum(runner, "play.launch.launchAt", to.wire_name());
    assert_eq!(runner.launch_at, to);
}

fn playing(at: LaunchAt) -> NativeRunner {
    let mut runner = paged(two_scans());
    set_launch_at(&mut runner, at);
    press_play(&mut runner);
    internal_pulses(&mut runner, 27);
    runner
}

fn page(runner: &NativeRunner) -> (usize, usize) {
    playing_page(runner, 0)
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

/// On every clock, scanning or not, the page comes on the behavior's step, the beat or the bar, and the line, the
/// steps and the count run on with an untouched layer's.
#[test]
fn a_picked_page_comes_in_at_launch_at_and_moves_nothing_else() {
    for (clock, scan) in CLOCKS
        .into_iter()
        .flat_map(|clock| [ScanMode::None, ScanMode::Scanning].map(|scan| (clock, scan)))
    {
        for (at, lands) in [(Step, 36), (Beat, 48), (Bar, 96)] {
            let mut runner = paged(one_layer(clock, "sequencer", scan));
            let mut untouched = paged(one_layer(clock, "sequencer", scan));
            for one in [&mut runner, &mut untouched] {
                set_launch_at(one, at);
                play_to(one, clock, Some(27));
            }
            pick(&mut runner, 3);
            assert_eq!(shown(&mut runner), Some(3));
            let case = format!("{clock:?}, {scan:?}, {at:?}");
            for pulse in 27..200 {
                let reached = runner.transport.swung_ppqn_pulse >= lands;
                let expected = if reached { (3, 1) } else { (1, 1) };
                assert_eq!(page(&runner), expected, "{case}, pulse {pulse}");
                let stands = |one: &NativeRunner| {
                    let count = one.serialized_state_for_layer(0).unwrap()["tickCounter"].clone();
                    (line(one, 0), count, one.transport.layer_clocks[0])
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
                r.xy.smoothing_ms = 0;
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
                r.layers[1].param_mods.slots_mut(ModulationAxis::X)[0] = Some(x_binding(r, PAGE_X));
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
        runner.layers[1].param_mods.slots_mut(ModulationAxis::X)[0] = None;
        let picked = shown(&mut runner).unwrap();
        assert!(picked > 1, "{way}");
        assert_eq!(page(&runner), (1, 1), "{way}");
        let saved = &runner.patch_payload().unwrap()["runtimeConfig"]["layers"][0]["build"];
        assert_eq!(saved["sequencer"]["pageX"], 1, "{way}");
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
    assert_eq!(runner.layers[0].waiting_page, Some(((2, 2), 96)));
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
        set_launch_at(&mut runner, at);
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
        assert_eq!(page(&runner), (2, 2), "{at:?}: a new scan turns no page");
    }
}

/// A new Scan Dir or Step Rate from the Launch and Rate pages and a page that wait for one bar all come
/// in, and the page stays also with Advance on.
#[test]
fn a_pick_over_a_waiting_scan_dir_or_step_rate_stays() {
    for (mode, column, advance) in [
        (PlayMode::Launch, 6, 0),
        (PlayMode::Launch, 6, 7),
        (PlayMode::Rate, 6, 7),
    ] {
        for pick_first in [false, true] {
            let mut runner = paged(one_layer(Clock::Internal, "sequencer", ScanMode::Scanning));
            if advance != 0 {
                set_menu_number(&mut runner, ADVANCE, advance);
            }
            press_play(&mut runner);
            internal_pulses(&mut runner, 27);
            if pick_first {
                pick(&mut runner, 4);
            }
            runner.active_play_mode = ActivePlayMode::Page(mode);
            grid_tap(&mut runner, column, 0);
            runner.active_play_mode = ActivePlayMode::None;
            if !pick_first {
                pick(&mut runner, 4);
            }
            internal_pulses(&mut runner, 68);
            assert!(runner.change_is_queued());
            internal_pulses(&mut runner, 1);
            assert_eq!(page(&runner), (4, 1), "{mode:?}, Advance {advance}");
            assert!(!runner.change_is_queued());
        }
    }
}

/// Stopped or paused a pick acts at once, while one that waited before the pause comes after Play
/// goes on; on a layer paused from the Launch page a pick comes at the bar.
#[test]
fn a_pick_on_a_still_layer() {
    let mut runner = paged(two_scans());
    pick(&mut runner, 2);
    assert_eq!(page(&runner), (2, 1));

    let mut runner = playing(Bar);
    pick(&mut runner, 2);
    play_key(&mut runner);
    assert_eq!(page(&runner), (1, 1));
    assert!(runner.change_is_queued());
    play_key(&mut runner);
    internal_pulses(&mut runner, 96 - 27);
    assert_eq!(page(&runner), (2, 1));

    for (picked, lands) in [(3, (3, 1)), (1, (1, 1))] {
        let mut runner = playing(Bar);
        pick(&mut runner, 2);
        play_key(&mut runner);
        pick(&mut runner, picked);
        assert_eq!(page(&runner), lands);
        assert_eq!(runner.layers[0].waiting_page, None);
        play_key(&mut runner);
        internal_pulses(&mut runner, 96);
        assert_eq!(page(&runner), lands);
        assert!(!runner.change_is_queued());
    }

    for clocks in [&LayerClock::ALL[..], &[LayerClock::Behavior]] {
        let mut runner = playing(Bar);
        for clock in clocks {
            runner.set_clock_paused(0, *clock, true);
        }
        pick(&mut runner, 2);
        internal_pulses(&mut runner, 95 - 27);
        assert_eq!(page(&runner), (1, 1), "{clocks:?}");
        internal_pulses(&mut runner, 1);
        assert_eq!(page(&runner), (2, 1), "{clocks:?}");
    }
}

/// Taps `action` for L1 on the Launch page at `step` and runs to where it comes.
fn launch(runner: &mut NativeRunner, action: LaunchAction) {
    runner.launch_at = Step;
    runner.press_launch(action, 0, false).unwrap();
    internal_pulses(runner, STEP);
}

/// Stop and a rewind take a waiting pick along; a restart, a Sync and another Launch At leave it waiting
/// for the moment it was picked with, and a behavior pick and a patch load drop it.
#[test]
fn what_ends_a_waiting_pick() {
    type Act = fn(&mut NativeRunner);
    let acts: [(&str, Act, bool); 7] = [
        ("Launch At", |r| set_launch_at(r, Step), false),
        ("Restart", |r| launch(r, LaunchAction::RestartLayer), false),
        (
            "Restart Scan",
            |r| launch(r, LaunchAction::RestartScan),
            false,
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
        ("rewind", |r| r.reset_transport_position(), true),
        ("Restart Layer", shift_back, false),
        ("Sync", |r| launch(r, LaunchAction::SyncLayer), false),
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
    assert_eq!(page(&runner), (1, 1), "a patch keeps the page that plays");
}

/// A smaller canvas keeps a waiting pick on its nearest page, also once it grows again, and drops it
/// where that page plays, as Load Defaults does.
#[test]
fn a_waiting_pick_follows_the_canvas() {
    let resize = |runner: &mut NativeRunner, pages: i32| {
        runner.catch_up_menu();
        set_menu_number(runner, PAGES_X, pages);
        runner.catch_up_menu();
    };
    let mut runner = playing(Bar);
    pick(&mut runner, 4);
    resize(&mut runner, 2);
    resize(&mut runner, 4);
    assert_eq!(shown(&mut runner), Some(2));
    assert!(runner.change_is_queued());
    internal_pulses(&mut runner, 96 - 27);
    assert_eq!(page(&runner), (2, 1));
    pick(&mut runner, 4);
    resize(&mut runner, 2);
    assert!(!runner.change_is_queued(), "page 2 plays");

    type Act = fn(&mut NativeRunner);
    let acts: [(&str, Act); 2] = [
        ("Pages X", |r| set_menu_number(r, PAGES_X, 1)),
        ("Load Defaults", |r| {
            drop(confirm_key(r, "behavior.typeDefaults"))
        }),
    ];
    for (name, act) in acts {
        for advance in [0, 8] {
            let mut runner = playing(Bar);
            if advance != 0 {
                set_menu_number(&mut runner, ADVANCE, advance);
            }
            pick(&mut runner, 4);
            act(&mut runner);
            assert!(!runner.change_is_queued(), "{name}, Advance {advance}");
            resize(&mut runner, 4);
            assert_eq!(shown(&mut runner), Some(1), "{name}, Advance {advance}");
        }
    }
}

/// Advance that turns to the waiting page before its bar leaves the pick waiting, until Advance goes
/// off there.
#[test]
fn a_pick_outlasts_an_advance_turn_to_its_page() {
    for goes_off in [false, true] {
        let mut runner = playing(Bar);
        set_menu_number(&mut runner, ADVANCE, 2);
        pick(&mut runner, 3);
        internal_pulses(&mut runner, 74 - 27);
        assert_eq!(page(&runner), (3, 1));
        assert!(runner.change_is_queued());
        if goes_off {
            runner.catch_up_menu();
            set_menu_number(&mut runner, ADVANCE, 0);
        }
        assert_eq!(runner.change_is_queued(), !goes_off);
        internal_pulses(&mut runner, 96 - 74);
        assert_eq!(page(&runner), (3, 1));
    }
}

/// A picked page plays also where a restart lands with it, on a layer that is paused too.
#[test]
fn a_restart_over_a_waiting_pick() {
    for paused in [false, true] {
        for advance in [0, 8] {
            let mut runner = playing(Bar);
            if advance != 0 {
                set_menu_number(&mut runner, ADVANCE, advance);
            }
            for clock in LayerClock::ALL {
                runner.set_clock_paused(0, clock, paused);
            }
            runner.launch_at = Step;
            pick(&mut runner, 3);
            launch(&mut runner, LaunchAction::RestartLayer);
            assert!(!runner.change_is_queued(), "{paused}");
            assert_eq!(super::playing_page(&runner, 0), (3, 1), "{paused}");
            assert_eq!(shown(&mut runner), Some(3), "{paused}");
        }
    }
}

/// Two pages, Advance 4 at Step Rate 1/16: page 2 plays, but at 1/1 page 1 plays for four bars. The
/// line reads it from its next step, and the menu row shows it.
#[test]
fn a_new_step_rate_plays_the_page_due_at_once() {
    let mut runner = paged(two_scans());
    set_menu_number(&mut runner, ADVANCE, 4);
    set_menu_enum(&mut runner, "algorithmStep", "1/16");
    press_play(&mut runner);
    internal_pulses(&mut runner, 30);
    assert_eq!(page(&runner), (2, 1));
    runner.catch_up_menu();
    set_menu_enum(&mut runner, "algorithmStep", "1/1");
    assert_eq!((page(&runner), shown(&mut runner)), ((1, 1), Some(1)));
}

/// A Sequencer picked while the song plays comes in on the page due, and menu row and patch say so.
#[test]
fn a_sequencer_picked_again_shows_and_saves_the_page_due() {
    let mut runner = paged(two_scans());
    set_menu_number(&mut runner, ADVANCE, 4);
    set_menu_enum(&mut runner, "algorithmStep", "1/8");
    press_play(&mut runner);
    select_behavior(&mut runner, "life");
    internal_pulses(&mut runner, 62);
    select_behavior(&mut runner, "sequencer");
    let saved = runner.patch_payload().unwrap();
    let saved = &saved["runtimeConfig"]["layers"][0]["build"]["sequencer"]["pageX"];
    assert_eq!(page(&runner), (2, 1));
    assert_eq!((shown(&mut runner), saved), (Some(2), &json!(2)));
}
