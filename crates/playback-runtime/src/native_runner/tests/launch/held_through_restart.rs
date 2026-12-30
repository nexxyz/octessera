//! Restart Layer on the Launch page, in the Build menu and by Shift + Back starts a layer over under the keys down on it: a
//! finger's and a Notes In key sound on until they go up, as at Pause Layer, and everything the
//! layer's steps started ends, but where a scan line plays on over the new world.

use super::super::midi_note_in::send_note;
use super::super::restart_layer::{restart_row, shift_back};
use super::*;
use crate::native_runner::link_arp_pool::PoolKey;
use crate::native_runner::live_keys::LiveFinger;

const RESTARTS: [&str; 3] = ["launch", "restart", "shift back"];

fn restart(runner: &mut NativeRunner, how: &str, layer: usize) {
    match how {
        "launch" => tap_and_land(runner, RestartLayer, layer),
        "restart" => restart_row(runner),
        _ => shift_back(runner),
    }
}

fn finger(runner: &mut NativeRunner, down: bool) -> Vec<RunnerMessage> {
    let kind = if down { "grid_press" } else { "grid_release" };
    device_input(runner, json!({ "type": kind, "x": 6, "y": 5 }))
}

/// L`layer + 1` in view, playing `behavior` or what the band gives it on a slot of its own that
/// holds.
fn in_view(layer: usize, behavior: Option<&str>) -> NativeRunner {
    played_from_the_start(layer, behavior, TriggerProbabilityMode::Full)
}

/// As `in_view`, with the layer's gate closed, so only hands sound on its slot.
fn hands_alone_in_view(layer: usize, behavior: Option<&str>) -> NativeRunner {
    played_from_the_start(layer, behavior, TriggerProbabilityMode::Zero)
}

fn played_from_the_start(
    layer: usize,
    behavior: Option<&str>,
    gate: TriggerProbabilityMode,
) -> NativeRunner {
    let mut runner = band();
    runner.test_set_midi_enabled(true);
    if let Some(behavior) = behavior {
        runner.select_layer_behavior(layer, behavior).unwrap();
    }
    runner.select_active_layer(layer).unwrap();
    runner.instruments[EMPTY].note_behavior = NoteBehavior::Hold;
    let link = &mut runner.layers[layer].link;
    link.activate.slot = EMPTY;
    link.deactivate.slot = EMPTY;
    link.note_preview = true;
    link.trigger_probability_mode = gate;
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    press_play(&mut runner);
    run_to(&mut runner, 30);
    runner
}

#[test]
fn a_finger_and_a_notes_in_key_sound_on_until_they_go_up() {
    for how in RESTARTS {
        for (layer, behavior) in [
            (WORLD, None),
            (LOOPER, None),
            (PATTERN, None),
            (PAGES, None),
            (WORLD, Some("keys")),
            (WORLD, Some("bounce")),
        ] {
            let case = format!("{how} L{} {behavior:?}", layer + 1);
            let mut runner = hands_alone_in_view(layer, behavior);
            finger(&mut runner, true);
            send_note(&mut runner, [0x90 + layer as u8, 30, 90]);
            let live = held_on(&runner, EMPTY);
            assert_eq!(live.len(), 2, "{case}");

            restart(&mut runner, how, layer);
            assert_eq!(held_on(&runner, EMPTY), live, "{case}: cut");
            let heard = pulse_by_pulse(&mut runner, 200);
            assert!(notes_of(&heard, EMPTY).is_empty(), "{case}: struck again");
            assert_eq!(held_on(&runner, EMPTY), live, "{case}: cut later");

            finger(&mut runner, false);
            assert_eq!(held_on(&runner, EMPTY), [30], "{case}");
            send_note(&mut runner, [0x80 + layer as u8, 30, 0]);
            assert!(held_on(&runner, EMPTY).is_empty(), "{case}: hangs");
        }
    }
}

/// A key down stays lit on Keys and on a Looper, and what the steps started ends at once, but for the
/// notes of a scan line, which a new world leaves alone.
#[test]
fn the_steps_own_notes_end_and_the_key_down_stays_lit() {
    for how in RESTARTS {
        for behavior in ["keys", "looper"] {
            let mut runner = in_view(WORLD, Some(behavior));
            finger(&mut runner, true);
            restart(&mut runner, how, WORLD);
            let lit = |runner: &NativeRunner| {
                let tiles = runner.layers[WORLD].engine.model().unwrap().tiles;
                tiles[5 * GRID_WIDTH + 6]
            };
            assert!(lit(&runner), "{how} {behavior}: dark");
            finger(&mut runner, false);
            internal_pulses(&mut runner, 30);
            assert!(!lit(&runner), "{how} {behavior}: stays lit");
        }
    }
    for how in ["restart", "shift back"] {
        for (layer, stay) in [(SCAN, true), (WORLD, false)] {
            let mut runner = in_view(layer, None);
            let before = held_on(&runner, EMPTY);
            assert!(!before.is_empty());
            restart(&mut runner, how, layer);
            let after = held_on(&runner, EMPTY);
            assert_eq!(after, if stay { before } else { Vec::new() }, "{how}");
        }
    }
}

/// The Arp goes on with the keys down alone, and ends with them.
#[test]
fn the_arp_goes_on_with_the_keys_down() {
    for how in RESTARTS {
        let mut runner = in_view(WORLD, Some("keys"));
        let arp = &mut runner.layers[WORLD].link.arp;
        arp.mode = ArpMode::Up;
        arp.octave_spread = 0;
        finger(&mut runner, true);
        send_note(&mut runner, [0x91, 30, 90]);
        let heard = notes_of(&pulse_by_pulse(&mut runner, 48), EMPTY);
        assert!(heard.len() > 2, "{heard:?}");
        restart(&mut runner, how, WORLD);
        let mut heard = notes_of(&pulse_by_pulse(&mut runner, 96), EMPTY);
        heard.sort_unstable();
        heard.dedup();
        assert_eq!(heard.len(), 2, "{how}: {heard:?}");
        finger(&mut runner, false);
        send_note(&mut runner, [0x81, 30, 0]);
        let heard = pulse_by_pulse(&mut runner, 96);
        assert!(notes_of(&heard, EMPTY).is_empty(), "{how}");
        assert!(held_on(&runner, EMPTY).is_empty(), "{how}");
    }
}

/// A Keys press at step quantize that still waits for its step sounds on it after the restart.
#[test]
fn a_quantized_press_still_waiting_plays_after_the_restart() {
    for how in RESTARTS {
        let mut runner = in_view(WORLD, Some("keys"));
        set_menu_enum(&mut runner, "layers.1.build.keys.quantize", "step");
        run_to(&mut runner, 49);
        finger(&mut runner, true);
        let mut heard = Vec::new();
        if how == "launch" {
            set_launch_at(&mut runner, Step);
            tap(&mut runner, RestartLayer, WORLD);
        } else {
            restart(&mut runner, how, WORLD);
        }
        heard.extend(internal_pulses(&mut runner, 24));
        assert_eq!(notes_of(&heard, EMPTY).len(), 1, "{how}");
        finger(&mut runner, false);
        internal_pulses(&mut runner, 24);
        assert!(held_on(&runner, EMPTY).is_empty(), "{how}: hangs");
    }
}

/// An overdubbing Looper started over under a key closes its recording there, as long as the key
/// was down until then: the loop plays it back with an end, and the key-up records nothing more.
#[test]
fn a_looper_closes_the_press_it_records_while_the_key_sounds_on() {
    for how in RESTARTS {
        for keyboard in [false, true] {
            let case = format!("{how}, keyboard {keyboard}");
            let mut runner = in_view(LOOPER, None);
            let config = json!({ "mode": "overdub", "lengthSteps": 16 });
            runner
                .replace_layer_engine_with_config(
                    LOOPER,
                    NativeBehavior::Looper,
                    config.clone(),
                    None,
                )
                .unwrap();
            runner.set_layer_behavior_config(LOOPER, config);
            run_to(&mut runner, 48);
            if keyboard {
                let mapping = runner.layers[LOOPER].engine.mapping_config().clone();
                let note = (0..127)
                    .find(|note| runner.layers[LOOPER].engine.tile_for_note(*note).is_some())
                    .unwrap_or_else(|| panic!("{mapping:?} plays no note"));
                send_note(&mut runner, [0x92, note, 90]);
            } else {
                finger(&mut runner, true);
            }
            run_to(&mut runner, 66);
            restart(&mut runner, how, LOOPER);
            assert_eq!(held_on(&runner, EMPTY).len(), 1, "{case}: cut");
            let events = |runner: &NativeRunner| {
                let state = runner.layers[LOOPER].engine.serialized_state().unwrap();
                let steps = state["steps"].as_array().unwrap().iter();
                let events = steps.flat_map(|step| step.as_array().unwrap().clone());
                events
                    .map(|event| event["kind"].as_str().unwrap().to_owned())
                    .collect::<Vec<_>>()
            };
            assert_eq!(events(&runner), ["press", "release"], "{case}");
            run_to(&mut runner, 80);
            if keyboard {
                let (channel, note) = runner.keyboard_keys()[0];
                send_note(&mut runner, [0x80 + channel, note, 0]);
            } else {
                finger(&mut runner, false);
            }
            assert!(held_on(&runner, EMPTY).is_empty(), "{case}: hangs");
            assert_eq!(events(&runner), ["press", "release"], "{case}");
        }
    }
}

/// A setting that starts the world over leaves a key down as Restart Layer does.
#[test]
fn a_setting_that_starts_the_world_over_leaves_the_key_down() {
    for (behavior, row, value) in [
        ("twinkle", "pattern", json!(3)),
        ("keys", "quantize", json!("step")),
    ] {
        let mut runner = hands_alone_in_view(WORLD, Some(behavior));
        finger(&mut runner, true);
        let live = held_on(&runner, EMPTY);
        assert_eq!(live.len(), 1, "{behavior}");
        let rebuilds = runner.layer_behavior_rebuilds;
        runner
            .apply_layer_behavior_config_deltas(WORLD, &[(row.into(), value)])
            .unwrap();
        assert_eq!(runner.layer_behavior_rebuilds, rebuilds + 1, "{behavior}");
        let heard = pulse_by_pulse(&mut runner, 60);
        assert!(
            notes_of(&heard, EMPTY).is_empty(),
            "{behavior}: struck again"
        );
        assert_eq!(held_on(&runner, EMPTY), live, "{behavior}");
        finger(&mut runner, false);
        internal_pulses(&mut runner, 30);
        assert!(held_on(&runner, EMPTY).is_empty(), "{behavior}: hangs");
    }
}

/// A key down that a step has struck again still sounds until it goes up, arpeggiated or not, as
/// at a transport pause: what the player holds counts, not what struck it last.
#[test]
fn a_key_down_that_a_step_struck_again_sounds_on() {
    for arpeggiated in [false, true] {
        for how in [
            "transport pause",
            "pause",
            "launch",
            "restart",
            "shift back",
        ] {
            let case = format!("{how}, arp {arpeggiated}");
            let mut runner = in_view(WORLD, Some("keys"));
            set_menu_enum(&mut runner, "layers.1.build.keys.quantize", "step");
            runner.layers[WORLD].link.activate.slot = EMPTY;
            runner.layers[WORLD].link.deactivate.slot = EMPTY;
            runner.refresh_all_layer_links();
            finger(&mut runner, true);
            pulse_by_pulse(&mut runner, 24);
            let pitch = held_on(&runner, EMPTY)[0];
            finger(&mut runner, false);
            pulse_by_pulse(&mut runner, 24);
            assert!(held_on(&runner, EMPTY).is_empty(), "{case}");

            if arpeggiated {
                let arp = &mut runner.layers[WORLD].link.arp;
                arp.mode = ArpMode::Up;
                arp.octave_spread = 0;
            }
            send_note(&mut runner, [0x91, pitch, 90]);
            finger(&mut runner, true);
            pulse_by_pulse(&mut runner, 24);
            match how {
                "transport pause" => play_key(&mut runner),
                "pause" => tap_and_land(&mut runner, PauseLayer, WORLD),
                _ => restart(&mut runner, how, WORLD),
            }
            if arpeggiated {
                let pools = &runner.link_arp.pools[WORLD];
                let key = Some(LiveFinger::Note(pitch));
                let held = |pooled: &PoolKey| pooled.press.finger == key;
                assert!(
                    pools[EMPTY].keys.iter().any(held),
                    "{case}: the arp lost it"
                );
            } else {
                assert_eq!(held_on(&runner, EMPTY), [pitch], "{case}: cut");
            }
            finger(&mut runner, false);
            send_note(&mut runner, [0x81, pitch, 0]);
            if how == "transport pause" {
                play_key(&mut runner);
            }
            pulse_by_pulse(&mut runner, 48);
            assert!(held_on(&runner, EMPTY).is_empty(), "{case}: hangs");
            let heard = pulse_by_pulse(&mut runner, 48);
            assert!(notes_of(&heard, EMPTY).is_empty(), "{case}: arp goes on");
        }
    }
}

/// A loop that strikes the note a Notes In key holds takes nothing from the key, which sounds on.
#[test]
fn a_notes_in_key_its_loop_strikes_too_sounds_on() {
    for how in ["pause", "restart", "shift back"] {
        let mut runner = in_view(LOOPER, None);
        runner.layers[LOOPER].link.activate.slot = EMPTY;
        runner.layers[LOOPER].link.deactivate.slot = EMPTY;
        runner.refresh_all_layer_links();
        let strike = |runner: &mut NativeRunner| {
            (0..60)
                .find_map(|_| {
                    notes_of(&internal_pulses(runner, 1), EMPTY)
                        .first()
                        .copied()
                })
                .expect("the loop strikes")
        };
        let pitch = strike(&mut runner);
        pulse_by_pulse(&mut runner, 1);
        send_note(&mut runner, [0x90 + LOOPER as u8, pitch, 90]);
        while strike(&mut runner) != pitch {}
        if how == "pause" {
            tap_and_land(&mut runner, PauseLayer, LOOPER);
        } else {
            restart(&mut runner, how, LOOPER);
        }
        assert_eq!(held_on(&runner, EMPTY), [pitch], "{how}: cut");
    }
}

/// A press that switched a Sequencer tile off holds through a restart, finger still down or not.
#[test]
fn a_tile_pressed_off_stays_off_through_a_restart() {
    for how in RESTARTS {
        for (layer, x) in [(SCAN, 0), (PAGES, 1)] {
            let mut runner = in_view(layer, None);
            assert!(place(&runner, layer).0[x], "{how} L{}", layer + 1);
            device_input(&mut runner, json!({ "type": "grid_press", "x": x, "y": 0 }));
            restart(&mut runner, how, layer);
            device_input(
                &mut runner,
                json!({ "type": "grid_release", "x": x, "y": 0 }),
            );
            assert!(!place(&runner, layer).0[x], "{how} L{}", layer + 1);
        }
    }
}
