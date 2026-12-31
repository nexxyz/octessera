//! One tile intensity through every path that plays a note: each plays the velocity the layer's
//! Amount and Offset make of it, once, and moves an Intensity Slot by it; at level 0 neither.

use super::binding_fixtures::volume_binding;
use super::intensity::velocities;
use super::key_model::keys_layers;
use super::midi_note_in::{playing_looper, send_note, tile_notes};
use super::scan_events::{scan_layer, set_actions};
use super::sequencer_levels::{press, release, set_low_med_high};
use super::*;

const TILE: (usize, usize) = (2, 3);

/// (intensity, Amount, Offset, the velocity it plays at).
const CASES: [(u8, u8, i32, Option<u8>); 9] = [
    (96, 100, 0, Some(96)),
    (40, 100, 0, Some(40)),
    (1, 100, 0, Some(1)),
    (127, 100, 0, Some(127)),
    (0, 100, 0, None),
    (100, 50, 20, Some(70)),
    (127, 200, 10, Some(127)),
    (40, 100, -60, None),
    (40, 0, 30, Some(30)),
];

fn scale(runner: &mut NativeRunner, amount_pct: u8, offset: i32) {
    let intensity = &mut runner.layers[0].link.intensity;
    (intensity.amount_pct, intensity.offset) = (amount_pct, offset);
    runner.refresh_all_layer_links();
}

/// Velocities on the internal lane.
fn played(messages: &[RunnerMessage]) -> Vec<u8> {
    velocities(&super::runner_messages::routed_events(messages, false))
}

fn steps(runner: &mut NativeRunner, count: u32) -> Vec<u8> {
    let step = runner.step_pulses_for_layer(0);
    (0..count)
        .flat_map(|_| played(&internal_pulses(runner, step)))
        .collect()
}

/// A playing Sequencer whose tiles all play at `intensity`, on instrument 1, On alone playing.
fn sequencer(intensity: u8) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    assert!(runner.layers[0]
        .engine
        .set_behavior_setting("intensity", &json!(intensity)));
    let link = &mut runner.layers[0].link;
    link.scan_mode = ScanMode::None;
    link.note_preview = false;
    link.activate.slot = 0;
    link.stable.slot = 0;
    link.deactivate.slot = 0;
    set_actions(
        &mut runner,
        0,
        [
            TriggerAction::NoteOn,
            TriggerAction::None,
            TriggerAction::NoteOff,
        ],
    );
    runner.refresh_all_layer_links();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner
}

type Path = fn(&mut NativeRunner) -> Vec<u8>;

/// Paths a tile of a behavior plays by, with the fewest notes each plays.
const TILE_PATHS: [(&str, usize, Path); 11] = [
    ("step", 1, |runner| {
        grid_tap(runner, TILE.0, TILE.1);
        steps(runner, 1)
    }),
    ("step of a layer not selected", 1, |runner| {
        grid_tap(runner, TILE.0, TILE.1);
        runner.select_active_layer(1).unwrap();
        steps(runner, 1)
    }),
    ("single step while paused", 1, |runner| {
        grid_tap(runner, TILE.0, TILE.1);
        runner.transport.transport = RuntimeTransportState::Paused;
        device_input(runner, json!({ "type": "button_fn", "pressed": true }));
        let messages = device_input(
            runner,
            json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
        );
        device_input(runner, json!({ "type": "button_fn", "pressed": false }));
        played(&messages)
    }),
    ("scan", 2, |runner| {
        scan_layer(runner, 0);
        grid_tap(runner, TILE.0, TILE.1);
        steps(runner, 16)
    }),
    ("scan through trigger probability", 2, |runner| {
        scan_layer(runner, 0);
        runner.layers[0].link.trigger_probability_mode = TriggerProbabilityMode::Custom;
        runner.layers[0].trigger_probability_map =
            [TileProbability::High; GRID_WIDTH * GRID_HEIGHT];
        grid_tap(runner, TILE.0, TILE.1);
        steps(runner, 160)
    }),
    ("Hold repeats", 3, |runner| {
        let on = TriggerAction::NoteOn;
        set_actions(runner, 0, [on, on, TriggerAction::NoteOff]);
        scan_layer(runner, 0);
        for x in 2..5 {
            grid_tap(runner, x, TILE.1);
        }
        steps(runner, 8)
    }),
    ("Note Preview press", 1, |runner| {
        runner.layers[0].link.note_preview = true;
        runner.refresh_all_layer_links();
        let down = press(runner, TILE);
        release(runner, TILE);
        down
    }),
    ("Delay", 1, |runner| {
        runner.layers[0].link.stamp_every_tile("1/2", 0);
        grid_tap(runner, TILE.0, TILE.1);
        steps(runner, 2)
    }),
    ("Retrig", 3, |runner| {
        runner.layers[0].link.stamp_every_tile("0", 2);
        grid_tap(runner, TILE.0, TILE.1);
        steps(runner, 2)
    }),
    ("Retrig of a live press", 2, |runner| {
        runner.layers[0].link.stamp_every_tile("0", 2);
        runner.layers[0].link.note_preview = true;
        runner.refresh_all_layer_links();
        steps(runner, 1);
        let mut notes = press(runner, TILE);
        let rest = runner.step_pulses_for_layer(0) - 1;
        notes.extend(played(&internal_pulses(runner, rest)));
        notes
    }),
    ("Arp turns", 3, |runner| {
        runner
            .edit_menu_key("instruments.0.noteBehavior", 1)
            .unwrap();
        runner.layers[0].link.arp.mode = ArpMode::Up;
        grid_tap(runner, TILE.0, TILE.1);
        steps(runner, 8)
    }),
];

/// The volume no Intensity Slot has moved yet.
const UNMOVED: u8 = 3;

fn bind_slot(runner: &mut NativeRunner) {
    runner.layers[0]
        .param_mods
        .slots_mut(ModulationAxis::Intensity)[0] = Some(volume_binding());
    runner.instruments[0].volume = UNMOVED;
}

/// Where a Slot on instrument 1's volume, 0 to 100, stands after notes at `level`.
fn slot_volume(level: Option<u8>) -> u8 {
    level.map_or(UNMOVED, |level| {
        (f64::from(level) * 100.0 / 127.0).round() as u8
    })
}

fn assert_plays(notes: &[u8], least: usize, velocity: Option<u8>, what: &str) {
    match velocity {
        Some(velocity) => {
            assert!(notes.len() >= least, "{what}: {notes:?}");
            assert!(
                notes.iter().all(|note| *note == velocity),
                "{what}: {notes:?}"
            );
        }
        None => assert!(notes.is_empty(), "{what}: {notes:?}"),
    }
}

#[test]
fn every_path_of_a_tile_plays_its_intensity_through_amount_and_offset() {
    for (intensity, amount, offset, velocity) in CASES {
        for (name, least, path) in TILE_PATHS {
            let mut runner = sequencer(intensity);
            scale(&mut runner, amount, offset);
            bind_slot(&mut runner);
            let notes = path(&mut runner);
            let what = format!("{name} at {intensity}, {amount} %, {offset}");
            assert_plays(&notes, least, velocity, &what);
            let volume = runner.instruments[0].volume;
            assert_eq!(volume, slot_volume(velocity), "{what}: the Slot");
        }
    }
}

/// A Notes In key, whose velocity 0 is its key-up, live and in its layer's Arp, on Keys and as a
/// Sequencer's Note Preview alike; its tile, the bottom left one, moves the X and Y Slots as a
/// finger there does.
#[test]
fn a_notes_in_key_plays_its_velocity_through_amount_and_offset() {
    for (key, amount, offset, velocity) in CASES.into_iter().filter(|case| case.0 > 0) {
        for (name, least, arp, keys) in [
            ("a key on Keys", 1, ArpMode::None, true),
            ("a key on a Sequencer", 1, ArpMode::None, false),
            ("a key's Arp turns", 3, ArpMode::Up, true),
        ] {
            let mut runner = if keys {
                keys_layers(true)
            } else {
                sequencer(127)
            };
            runner.test_set_midi_enabled(true);
            runner.midi.notes_in = true;
            runner.layers[0].link.note_preview = true;
            runner.layers[0].link.arp.mode = arp;
            scale(&mut runner, amount, offset);
            bind_slot(&mut runner);
            let mods = &mut runner.layers[0].param_mods;
            for (axis, instrument) in [(ModulationAxis::X, 1), (ModulationAxis::Y, 2)] {
                let mut binding = volume_binding();
                binding.key = binding.key.replace(".0.", &format!(".{instrument}."));
                mods.slots_mut(axis)[0] = Some(binding);
            }
            runner.instruments[1].volume = UNMOVED;
            runner.instruments[2].volume = UNMOVED;
            let mut notes = played(&send_note(&mut runner, [0x90, 60, key]));
            if keys {
                notes.extend(steps(&mut runner, 8));
            }
            let what = format!("{name} at {key}, {amount} %, {offset}");
            assert_plays(&notes, least, velocity, &what);
            let volumes = [0, 1, 2].map(|slot| runner.instruments[slot].volume);
            let on_tile = velocity.map_or(UNMOVED, |_| 0);
            let moved = [slot_volume(velocity), on_tile, on_tile];
            assert_eq!(volumes, moved, "{what}: the Slots");
        }
    }
}

/// The keys of a chord come one by one, so its last one sets the Slot; a key let up and a key its
/// layer plays nothing for leave it.
#[test]
fn the_last_key_down_that_plays_sets_the_intensity_slot() {
    let mut runner = keys_layers(true);
    runner.test_set_midi_enabled(true);
    runner.midi.notes_in = true;
    bind_slot(&mut runner);
    for (note, velocity) in [(60, 127), (64, 40), (67, 80)] {
        assert_eq!(
            played(&send_note(&mut runner, [0x90, note, velocity])),
            [velocity]
        );
        assert_eq!(runner.instruments[0].volume, slot_volume(Some(velocity)));
    }
    send_note(&mut runner, [0x80, 67, 0]);
    assert_eq!(runner.instruments[0].volume, slot_volume(Some(80)));
    runner.layers[0].link.activate.slot = usize::MAX;
    runner.refresh_all_layer_links();
    assert!(played(&send_note(&mut runner, [0x90, 62, 20])).is_empty());
    assert_eq!(runner.instruments[0].volume, slot_volume(Some(80)));
}

/// A key an overdubbing Looper records and lets up on the next step.
fn record_key(runner: &mut NativeRunner, note: u8, velocity: u8) -> Vec<u8> {
    let live = played(&send_note(runner, [0x90, note, velocity]));
    send_note(runner, [0x80, note, 0]);
    live
}

/// A key recorded into a Looper replays at its velocity through Amount and Offset as they are at
/// the replay, whether they were turned before the recording or after it, also from a save.
#[test]
fn a_looper_replays_a_keys_velocity_through_amount_and_offset_once() {
    let note = tile_notes()[0];
    for (key, amount, offset, velocity) in CASES.into_iter().filter(|case| case.0 > 0) {
        for (turned_first, saved) in [(true, false), (false, false), (false, true)] {
            // A key its layer plays at 0 is not recorded.
            if turned_first && velocity.is_none() {
                continue;
            }
            let what = format!("{key}, {amount} %, {offset}, {turned_first}, {saved}");
            let mut runner = playing_looper();
            if turned_first {
                scale(&mut runner, amount, offset);
                assert_eq!(record_key(&mut runner, note, key), [velocity.unwrap()]);
            } else {
                assert_eq!(record_key(&mut runner, note, key), [key], "{what}");
                scale(&mut runner, amount, offset);
            }
            if saved {
                let patch = runner.patch_payload().unwrap();
                runner.apply_patch_payload_preserving_device(patch).unwrap();
                super::midi_note_in::press_play(&mut runner);
            }
            bind_slot(&mut runner);
            assert_plays(&steps(&mut runner, 4), 1, velocity, &what);
            let volume = runner.instruments[0].volume;
            assert_eq!(volume, slot_volume(velocity), "{what}: the Slot");
        }
    }
}

/// (Amount, Offset, the velocity a grid press, always at 96, plays at).
const PRESS_CASES: [(u8, i32, Option<u8>); 6] = [
    (100, 0, Some(96)),
    (50, 20, Some(68)),
    (200, 10, Some(127)),
    (100, -60, Some(36)),
    (0, 30, Some(30)),
    (100, -96, None),
];

/// A Keys press plays as it goes down, and a Looper pad again at each replay.
#[test]
fn a_keys_press_and_a_looper_pad_play_the_default_intensity_through_amount_and_offset() {
    for (amount, offset, velocity) in PRESS_CASES {
        for looper in [false, true] {
            let what = format!("Looper {looper}, {amount} %, {offset}");
            let mut runner = if looper {
                playing_looper()
            } else {
                keys_layers(true)
            };
            scale(&mut runner, amount, offset);
            bind_slot(&mut runner);
            assert_plays(&press(&mut runner, TILE), 1, velocity, &what);
            let volume = runner.instruments[0].volume;
            assert_eq!(volume, slot_volume(velocity), "{what}: the Slot");
            release(&mut runner, TILE);
            if looper {
                assert_plays(&steps(&mut runner, 4), 1, velocity, &what);
            }
        }
    }
}

/// Sequencer tiles of one step on one key, at Low, High and Med, play it once, at the loudest of
/// their levels.
#[test]
fn tiles_merged_on_one_key_play_the_loudest() {
    for (amount, offset, velocity) in [
        (100, 0, Some(127)),
        (50, 20, Some(84)),
        (100, -60, Some(67)),
        (0, 30, Some(30)),
        (100, -127, None),
    ] {
        let mut runner = sequencer(96);
        runner.rebuild_menu();
        set_low_med_high(&mut runner);
        for (x, turn) in [(2, -1), (5, 1), (6, 0)] {
            grid_tap(&mut runner, x, TILE.1);
            if turn != 0 {
                press(&mut runner, (x, TILE.1));
                turn_main(&mut runner, turn);
                release(&mut runner, (x, TILE.1));
            }
        }
        runner.layers[0].link.x_steps = 0;
        scale(&mut runner, amount, offset);
        bind_slot(&mut runner);
        let velocities = velocity.into_iter().collect::<Vec<_>>();
        assert_eq!(steps(&mut runner, 1), velocities, "{amount} %, {offset}");
        let volume = runner.instruments[0].volume;
        assert_eq!(
            volume,
            slot_volume(velocity),
            "{amount} %, {offset}: the Slot"
        );
    }
}
