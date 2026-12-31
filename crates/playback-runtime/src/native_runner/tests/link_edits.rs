//! Link and Build settings changed while a layer plays: whichever control changes them, they come at
//! the layer's next step and put what they move where it would be had it always run that way. Restart
//! Layer in the Build menu and a behavior pick go on in time too.

use super::audio_restart_persistence::back;
use super::bound_behavior_actions::select_layer;
use super::in_place_menu_actions::press_key;
use super::midi_note_in::press_play;
use super::restart_layer::{restart_row, shift_back};
use super::tempo_modulation::{map_cc, send_cc, set_menu_enum, set_menu_number};
use super::two_scans::*;
use super::*;
use crate::native_runner::launch::LaunchAction;
use ScanDirection::{Forward, PingPong, Reverse};

mod ping_pong;

type Edit = fn(&mut NativeRunner);

const RATE: &str = "layers.0.algorithmStep";
const DIRECTION: &str = "layers.0.link.scanDirection";

/// L1 scanning a Sequencer at 1/8 in two sections, a diagonal lit.
fn lit_scan(clock: Clock) -> NativeRunner {
    let mut runner = one_layer(clock, "sequencer", ScanMode::Scanning);
    runner.layers[0].link.scan_unit = "1/8".into();
    runner.layers[0].link.scan_sections = 2;
    scan_every_lit_step(&mut runner.layers[0].link);
    runner.refresh_all_layer_links();
    for x in 0..GRID_WIDTH {
        grid_tap(&mut runner, x, x * 3 % GRID_HEIGHT);
    }
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    runner
}

/// From its next step on the layer plays as one that had the new setting since Play: each scan setting,
/// on each clock, changed on a step and between two, with nothing left waiting.
#[test]
fn every_scan_setting_comes_in_time_at_the_next_step() {
    for (clock, (field, delta)) in CLOCKS.into_iter().flat_map(|clock| {
        [
            ("scanAxis", -1),
            ("scanUnit", 1),
            ("scanUnit", -2),
            ("scanDirection", 1),
            ("scanDirection", 2),
            ("scanSections", 1),
            ("scanMapping", 1),
        ]
        .map(|setting| (clock, setting))
    }) {
        for at in [24, 29, 89] {
            let [mut runner, mut since_play] = [lit_scan(clock), lit_scan(clock)];
            let key = format!("layers.0.link.{field}");
            turn_row(&mut since_play, &key, delta);
            play_to(&mut runner, clock, Some(at));
            play_to(&mut since_play, clock, Some(at));
            turn_row(&mut runner, &key, delta);
            assert!(!runner.change_is_queued());
            let case = format!("{clock:?}, {field} by {delta} at {at}");
            assert_eq!(
                runner.transport.layer_clocks, since_play.transport.layer_clocks,
                "{case}"
            );
            let mut heard = 0;
            for pulse in at + 1..at + 300 {
                let [ours, theirs] = [&mut runner, &mut since_play].map(|one| {
                    let messages = pulses(one, clock, 1);
                    (line(one, 0), musical_note_ons(&messages))
                });
                // The step after the edit and the one before it stay as each was played.
                if pulse > at + 48 {
                    assert_eq!(ours, theirs, "{case}, pulse {pulse}");
                    heard += ours.1.len();
                }
            }
            assert!(heard > 0, "{case}");
        }
    }
}

/// A new Step Rate of any length too, on worlds, patterns and loops.
#[test]
fn a_new_step_rate_comes_in_time_at_the_next_step() {
    for clock in CLOCKS {
        for behavior in ["life", "sequencer", "looper", "euclid"] {
            for rate in ["1/4T", "1/2", "1/1", "1/32T", "1/16"] {
                for scan in [ScanMode::None, ScanMode::Scanning] {
                    let [mut runner, mut since_play] =
                        [(); 2].map(|()| one_layer(clock, behavior, scan));
                    set_menu_enum(&mut since_play, "algorithmStep", rate);
                    play_to(&mut runner, clock, Some(27));
                    play_to(&mut since_play, clock, Some(27));
                    set_menu_enum(&mut runner, "algorithmStep", rate);
                    assert!(!runner.change_is_queued());
                    for pulse in 27..200 {
                        assert_eq!(
                            runner.transport.layer_clocks, since_play.transport.layer_clocks,
                            "{clock:?}, {behavior}, {rate}, {scan:?}, {pulse}"
                        );
                        pulses(&mut runner, clock, 1);
                        pulses(&mut since_play, clock, 1);
                    }
                }
            }
        }
    }
}

/// The menu, an Aux, a MIDI CC, a fader and another layer's X slot, on a Scan Dir and a Step Rate:
/// all play the new setting from the next step, in time, and save it.
#[test]
fn every_way_to_change_a_setting_does_the_same() {
    fn bind_x(runner: &mut NativeRunner, key: &str) {
        select_layer(runner, 1);
        grid_tap(runner, 4, 2);
        select_layer(runner, 0);
        runner.layers[1].param_mods.slots_mut(ModulationAxis::X)[0] = Some(x_binding(runner, key));
    }
    fn bind_aux(runner: &mut NativeRunner, key: &str) {
        runner.aux_bindings[0] = Some(NativeAuxBinding {
            turn_key: Some(key.into()),
            press_action: None,
        });
    }
    fn bind_cc(runner: &mut NativeRunner, key: &str) {
        runner.test_set_midi_enabled(true);
        map_cc(runner, 0, key);
    }
    fn bind_fader(runner: &mut NativeRunner, key: &str) {
        press_key(runner, &format!("play.faders.6.target.{key}"));
        runner.active_play_mode = ActivePlayMode::Page(PlayMode::Faders);
    }
    type Way = fn(&mut NativeRunner, &str);
    let ways: [(&str, Way, Way); 5] = [
        (
            "menu",
            |_, _| {},
            |r, key| {
                let key = if key == RATE { "algorithmStep" } else { key };
                turn_row(r, key, 1);
            },
        ),
        ("Aux", bind_aux, |r, _| {
            let turn = json!({ "type": "encoder_turn", "id": "aux1", "delta": 1 });
            device_input(r, turn);
        }),
        ("CC", bind_cc, |r, _| {
            send_cc(r, 1, 64);
        }),
        ("fader", bind_fader, |r, _| grid_tap(r, 6, 7)),
        ("X slot", bind_x, |r, _| {
            internal_pulses(r, 2 * STEP);
        }),
    ];
    for (way, bind, edit) in ways {
        for key in [DIRECTION, RATE] {
            let mut runner = two_scans();
            bind(&mut runner, key);
            press_play(&mut runner);
            internal_pulses(&mut runner, 2 * STEP + 3);
            let before = (
                runner.layers[0].link.scan_direction,
                runner.layer_step_rate_pulses(0),
            );
            edit(&mut runner, key);
            runner.layers[1].param_mods.slots_mut(ModulationAxis::X)[0] = None;
            let link = &runner.layers[0].link;
            let now = (link.scan_direction, runner.layer_step_rate_pulses(0));
            assert_ne!(now, before, "{way}, {key}");
            assert!(!runner.change_is_queued(), "{way}, {key}");
            let saved = &runner.patch_payload().unwrap()["runtimeConfig"]["layers"][0];
            let unit = crate::timing_units::note_unit_from_pulses(now.1);
            assert_eq!(saved["build"]["stepRate"], unit, "{way}");
            assert_eq!(saved["link"]["scanDirection"], json!(now.0), "{way}");
            internal_pulses(&mut runner, 2 * STEP);
            for clock in LayerClock::ALL {
                assert!(runner.clock_stands_in_time(0, clock), "{way}, {key}");
            }
            let along = runner.transport.current_ppqn_pulse as usize / 12;
            let pass = along % PASS;
            let at = match now.0 {
                Forward => pass,
                Reverse => PASS - 1 - pass,
                PingPong if (along / PASS).is_multiple_of(2) => pass,
                PingPong => PASS - 1 - pass,
            };
            assert_eq!(column(&runner, 0), at, "{way}, {key}");
        }
    }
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

/// Restart Layer from the menu, Shift + Back, an Aux click and a Faders tile acts at once and leaves
/// the line in time, where it was.
#[test]
fn every_restart_layer_leaves_the_line_in_time() {
    let routes: [(&str, Edit); 4] = [
        ("menu row", restart_row),
        ("Shift + Back", shift_back),
        ("Aux click", aux_click),
        ("Faders tile", fader_tile),
    ];
    for (route, restart) in routes {
        let mut runner = two_scans();
        bind_restart(&mut runner);
        press_play(&mut runner);
        assert_eq!(columns(&mut runner, 0, 3), [1, 2, 3], "{route}");
        internal_pulses(&mut runner, 5);
        restart(&mut runner);
        assert!(!runner.change_is_queued(), "{route}");
        internal_pulses(&mut runner, STEP - 6);
        assert_eq!(column(&runner, 0), 3, "{route}");
        internal_pulses(&mut runner, 1);
        assert_eq!([column(&runner, 0), column(&runner, 1)], [4, 4], "{route}");
        assert_eq!(runner.transport.layer_clocks[0].line.ticks, 5, "{route}");
    }
}

/// A behavior picked over another while playing, on every clock and on a step or between two, runs as
/// one that scanned since Play.
#[test]
fn a_behavior_picked_while_playing_runs_as_one_scanning_since_play() {
    let count = |runner: &NativeRunner| {
        runner.serialized_state_for_layer(0).unwrap()["tickCounter"].clone()
    };
    for clock in CLOCKS {
        for from in ["life", "none"] {
            for to in ["sequencer", "euclid"] {
                for at in [None, Some(0), Some(3), Some(48), Some(53), Some(103)] {
                    let mut since_play = one_layer(clock, to, ScanMode::Scanning);
                    let mut runner = one_layer(clock, from, ScanMode::None);
                    play_to(&mut since_play, clock, at);
                    play_to(&mut runner, clock, at);
                    select_behavior(&mut runner, to);
                    set_scan_mode(&mut runner, ScanMode::Scanning);
                    // The line shows from its first step on.
                    pulses(&mut runner, clock, 12);
                    pulses(&mut since_play, clock, 12);
                    for pulse in 0..192 {
                        let case = format!("{clock:?}, {to} over {from} at {at:?}, {pulse}");
                        assert_eq!(line(&runner, 0), line(&since_play, 0), "{case}");
                        assert_eq!(count(&runner), count(&since_play), "{case}");
                        pulses(&mut runner, clock, 1);
                        pulses(&mut since_play, clock, 1);
                    }
                }
            }
        }
    }
}

/// L2's X turns L1's Scan Mode on inside a step, which swing can place between two clock pulses: L1
/// steps where one scanning since Play does, and plays no step twice.
#[test]
fn a_scan_mode_turned_on_by_another_layers_step_steps_in_time() {
    for swing in [4, 5, 7, 1] {
        for unit in ["1/8", "1/16", "1/16T", "1/32"] {
            for lit in [4, 5, 7] {
                let started = |scan_mode| {
                    let mut runner = one_layer(Clock::Internal, "sequencer", scan_mode);
                    (runner.transport.swing_a, runner.transport.swing_b) = (swing, swing);
                    runner.select_layer_behavior(1, "sequencer").unwrap();
                    runner.layers[1].link.scan_unit = unit.into();
                    runner
                };
                let mut since_play = started(ScanMode::Scanning);
                let mut runner = started(ScanMode::None);
                let binding = x_binding(&runner, "layers.0.link.scanMode");
                select_layer(&mut runner, 1);
                grid_tap(&mut runner, lit, 2);
                select_layer(&mut runner, 0);
                runner.layers[1].param_mods.slots_mut(ModulationAxis::X)[0] = Some(binding);
                for runner in [&mut runner, &mut since_play] {
                    play_to(runner, Clock::Internal, Some(1));
                }
                let mut waited = 1;
                while runner.layers[0].link.scan_mode == ScanMode::None {
                    assert!(waited < 96, "L2 never turned it on");
                    for runner in [&mut runner, &mut since_play] {
                        pulses(runner, Clock::Internal, 1);
                    }
                    waited += 1;
                }
                for pulse in 0..192 {
                    assert_eq!(
                        runner.transport.layer_clocks[0], since_play.transport.layer_clocks[0],
                        "swing {swing}, {unit}, column {lit}, pulse {pulse}"
                    );
                    pulses(&mut runner, Clock::Internal, 1);
                    pulses(&mut since_play, Clock::Internal, 1);
                }
            }
        }
    }
}

fn page(runner: &NativeRunner) -> usize {
    playing_page(runner, 0).0
}

/// Advance 8 turns the page with every bar in each Scan Dir, also after a change of it.
#[test]
fn advance_turns_the_page_with_the_bar_in_every_scan_dir() {
    for from in ScanDirection::ALL {
        for to in ScanDirection::ALL {
            let mut runner = two_scans();
            turn_row(&mut runner, "layers.0.build.sequencer.pagesX", 1);
            set_menu_number(&mut runner, "layers.0.build.sequencer.advanceSteps", 8);
            set_direction(&mut runner, from);
            press_play(&mut runner);
            internal_pulses(&mut runner, 5 * STEP);
            set_direction(&mut runner, to);
            let mut shown = page(&runner);
            let mut turns = 0;
            for _ in 0..3 * PASS {
                internal_pulses(&mut runner, STEP);
                let now = page(&runner);
                if now != shown {
                    turns += 1;
                    assert_eq!(column(&runner, 1), 0, "{from:?} to {to:?}");
                }
                shown = now;
            }
            assert_eq!(turns, 3, "{from:?} to {to:?}");
        }
    }
}

/// From where a new Step Rate comes in the two pages play as if it had been set since Play.
#[test]
fn a_new_step_rate_keeps_the_page_turns_in_time() {
    for (advance, expected) in [(16, vec![96, 192, 288]), (8, vec![48, 96, 144, 192])] {
        let mut runner = one_layer(Clock::Internal, "sequencer", ScanMode::None);
        turn_row(&mut runner, "layers.0.build.sequencer.pagesX", 1);
        set_menu_number(
            &mut runner,
            "layers.0.build.sequencer.advanceSteps",
            advance,
        );
        play_to(&mut runner, Clock::Internal, Some(27));
        set_menu_enum(&mut runner, "algorithmStep", "1/16");
        let mut turns = Vec::new();
        let mut shown = page(&runner);
        for pulse in 28..=*expected.last().unwrap() {
            if pulse == 130 {
                shift_back(&mut runner);
                shown = page(&runner);
            }
            internal_pulses(&mut runner, 1);
            let now = page(&runner);
            if now != shown {
                turns.push(pulse);
            }
            shown = now;
        }
        assert_eq!(turns, expected, "Advance {advance}");
    }
}

/// After a restart a new Advance counts from there: page 1 plays its 8 steps in full.
#[test]
fn a_new_advance_counts_from_the_restart() {
    let mut runner = one_layer(Clock::Internal, "sequencer", ScanMode::None);
    turn_row(&mut runner, "layers.0.build.sequencer.pagesX", 1);
    set_menu_number(&mut runner, "layers.0.build.sequencer.advanceSteps", 3);
    play_to(&mut runner, Clock::Internal, Some(48));
    runner
        .press_launch(LaunchAction::RestartBehavior, 0, false)
        .unwrap();
    internal_pulses(&mut runner, 96 - 48);
    runner.catch_up_menu();
    set_menu_number(&mut runner, "layers.0.build.sequencer.advanceSteps", 8);
    let mut steps = 0;
    while page(&runner) == 1 {
        internal_pulses(&mut runner, 12);
        steps += 1;
    }
    assert_eq!(steps, 8);
}

/// A setting that starts the world over leaves the line where it is.
#[test]
fn a_setting_that_restarts_the_world_keeps_the_line() {
    let mut runner = two_scans();
    select_behavior(&mut runner, "boids");
    turn_row(&mut runner, "layers.0.link.scanMode", 1);
    press_play(&mut runner);
    internal_pulses(&mut runner, 4 * STEP);
    let config = runner.layer_behavior_config(0);
    runner.restart_layer_world(0, &config, |_| {}).unwrap();
    assert_eq!(columns(&mut runner, 0, 2), [5, 6]);
}

/// A full config that turns a layer's scan on while the transport runs starts its line in time.
#[test]
fn a_config_applied_while_playing_puts_a_new_scan_in_time() {
    let mut scanning = one_layer(Clock::Internal, "sequencer", ScanMode::Scanning);
    let payload = scanning.config_payload();
    let mut runner = one_layer(Clock::Internal, "life", ScanMode::None);
    play_to(&mut runner, Clock::Internal, Some(53));
    play_to(&mut scanning, Clock::Internal, Some(53));
    runner.apply_config_payload(payload).unwrap();
    assert_eq!(runner.layers[0].link.scan_mode, ScanMode::Scanning);
    for pulse in 0..192 {
        assert_eq!(
            runner.transport.layer_clocks[0], scanning.transport.layer_clocks[0],
            "{pulse}"
        );
        internal_pulses(&mut runner, 1);
        internal_pulses(&mut scanning, 1);
        if pulse > 12 {
            assert_eq!(line(&runner, 0), line(&scanning, 0), "{pulse}");
        }
    }
}
