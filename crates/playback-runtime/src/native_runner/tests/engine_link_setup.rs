//! Every layer's engine holds the setup its Link makes, selected or not, after every way a Link
//! changes: each menu row, each kind of binding, a behavior pick, a stamp, a change landing on its
//! beat or bar, a load. It gets it once, when the change is made, so a step, a press and a key
//! build none.

use super::audio_restart_persistence::press;
use super::in_place_menu_actions::press_key;
use super::midi_note_in::{audio, keyboard_runner, press_play, send_note};
use super::tempo_modulation::{map_cc, send_cc, set_menu_enum};
use super::*;
use crate::native_menu::{NativeMenuItem, NativeMenuValue};
use crate::native_runner::play_pages::PLAY_PAGES;
use platform_core::{InterpretationProfile, MappingConfig};

/// The selected layer and one that is not.
const LAYERS: [usize; 2] = [0, 2];

/// Every engine holds what its layer's Link makes now.
pub(super) fn assert_engines_follow(runner: &NativeRunner, after: &str) {
    for (index, layer) in runner.layers.iter().enumerate() {
        let fresh = (
            runner.interpretation_profile_for_layer(index),
            runner.mapping_config_for_layer(index),
        );
        assert_eq!(setup(layer), fresh, "L{} after {after}", index + 1);
    }
}

fn setup(layer: &NativeLayer) -> (InterpretationProfile, MappingConfig) {
    let engine = &layer.engine;
    (
        engine.interpretation_profile().clone(),
        engine.mapping_config().clone(),
    )
}

fn setups(runner: &NativeRunner) -> Vec<(InterpretationProfile, MappingConfig)> {
    runner.layers.iter().map(setup).collect()
}

/// L1 and L3 on Keys, whose presses play live; the rest empty.
fn two_layers() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for layer in 0..runner.layers.len() {
        let behavior = if LAYERS.contains(&layer) {
            "keys"
        } else {
            "none"
        };
        runner.select_layer_behavior(layer, behavior).unwrap();
    }
    runner.xy.smoothing_ms = 0;
    runner.test_set_midi_enabled(true);
    runner.rebuild_menu();
    runner
}

/// `two_layers` with both scanning in two sections.
fn two_scans() -> NativeRunner {
    let mut runner = two_layers();
    for layer in LAYERS {
        let row = |field: &str| format!("layers.{layer}.link.{field}");
        set_menu_enum(&mut runner, &row("scanMode"), "scanning");
        set_menu_enum(&mut runner, &row("scanSections"), "2");
    }
    runner.catch_up_menu();
    runner
}

fn link_rows(item: &NativeMenuItem, prefix: &str, rows: &mut Vec<String>) {
    let value = matches!(
        item.value,
        NativeMenuValue::Enum { .. }
            | NativeMenuValue::Number { .. }
            | NativeMenuValue::Bool { .. }
    );
    if let Some(key) = item
        .key
        .as_ref()
        .filter(|key| value && key.starts_with(prefix))
    {
        rows.push(key.clone());
    }
    for child in &item.children {
        link_rows(child, prefix, rows);
    }
}

/// Turns the menu row `key` one detent on, or back from its end.
fn turn_row(runner: &mut NativeRunner, key: &str) {
    if !runner.menu.focus_item_key(key) {
        return;
    }
    let shown = |runner: &NativeRunner| runner.menu.item_for_key(key).map(|item| item.value);
    let before = shown(runner);
    press(runner);
    turn_main(runner, 1);
    if shown(runner) == before {
        turn_main(runner, -1);
    }
    press(runner);
    runner.flush_pending_deferred_work_now().unwrap();
    runner.catch_up_menu();
}

#[test]
fn every_menu_row_of_a_link_reaches_its_layers_engine() {
    for layer in LAYERS {
        let prefix = format!("layers.{layer}.link.");
        let mut moved = std::collections::BTreeSet::new();
        let mut rows = Vec::new();
        link_rows(&two_scans().menu.root, &prefix, &mut rows);
        for key in rows {
            let mut runner = two_scans();
            let before = setups(&runner);
            turn_row(&mut runner, &key);
            assert_engines_follow(&runner, &key);
            if setups(&runner) != before {
                moved.insert(key[prefix.len()..].to_string());
            }
        }
        let expected = [
            "intensity.amountPct",
            "intensity.offset",
            "liveInst",
            "mapping.activate.action",
            "mapping.activate.slot",
            "mapping.deactivate.action",
            "mapping.deactivate.slot",
            "mapping.stable.action",
            "mapping.stable.slot",
            "notePreview",
            "pitch.highestNote",
            "pitch.lowestNote",
            "pitch.mode",
            "pitch.outOfRange",
            "pitch.root",
            "pitch.startingNote",
            "pitch.xSteps",
            "pitch.ySteps",
            "scanAxis",
            "scanDirection",
            "scanMapping",
            "scanMode",
            "scanSections",
        ];
        assert_eq!(moved.into_iter().collect::<Vec<_>>(), expected);
    }
}

fn open_page(runner: &mut NativeRunner, mode: PlayMode) {
    let page = PLAY_PAGES.iter().find(|page| page.mode == mode).unwrap();
    runner
        .select_play_page_from_fn_grid(page.bank, page.row)
        .unwrap();
}

fn tap_live(runner: &mut NativeRunner, tile: usize) {
    runner.active_play_mode = ActivePlayMode::None;
    grid_tap(runner, tile, tile);
}

type Move = fn(&mut NativeRunner, usize);

/// Each kind of binding, by the picker it is bound in, with what moves it to one of eight places.
const BINDINGS: [(&str, Move); 8] = [
    ("aux:0:turn", |runner, place| {
        let delta = if place < 4 { -1 } else { 1 };
        device_input(
            runner,
            json!({ "type": "encoder_turn", "id": "aux1", "delta": delta }),
        );
    }),
    ("midiCc.0.target", |runner, place| {
        send_cc(runner, 1, place as u8 * 18);
    }),
    ("play.faders.0.target", |runner, place| {
        open_page(runner, PlayMode::Faders);
        grid_tap(runner, 0, place);
    }),
    ("xy:x", |runner, place| {
        open_page(runner, PlayMode::Xy);
        grid_tap(runner, place, 0);
    }),
    ("xy:y", |runner, place| {
        open_page(runner, PlayMode::Xy);
        grid_tap(runner, 0, place);
    }),
    ("param:0:x:0", tap_live),
    ("param:0:y:0", tap_live),
    ("param:0:intensity:0", |runner, place| {
        assert!(runner.apply_key_intensity(0, place as u8 * 18));
    }),
];

#[test]
fn every_kind_of_binding_reaches_its_layers_engine() {
    for (target, move_to) in BINDINGS {
        for key in LAYERS.into_iter().flat_map(|layer| {
            [
                "pitch.xSteps",
                "pitch.root",
                "notePreview",
                "scanMode",
                "scanAxis",
            ]
            .map(|field| format!("layers.{layer}.link.{field}"))
        }) {
            let mut runner = two_scans();
            if target == "midiCc.0.target" {
                map_cc(&mut runner, 0, &key);
            } else {
                press_key(&mut runner, &format!("{target}.{key}"));
            }
            let mut moved = false;
            for place in [1, 6, 3, 7, 0] {
                let before = setups(&runner);
                move_to(&mut runner, place);
                let case = format!("{target} moved {key} to {place}");
                assert_engines_follow(&runner, &case);
                moved |= setups(&runner) != before;
            }
            assert!(moved, "{target} never moved {key}");
        }
    }
}

#[test]
fn a_change_landing_on_its_beat_or_bar_reaches_its_layers_engine() {
    for layer in LAYERS {
        for change_at in ["step", "beat", "bar"] {
            for field in [
                "scanMode",
                "scanAxis",
                "scanDirection",
                "scanSections",
                "scanMapping",
            ] {
                let mut runner = two_scans();
                let row = |field: &str| format!("layers.{layer}.link.{field}");
                set_menu_enum(&mut runner, &row("changeAt"), change_at);
                runner.catch_up_menu();
                press_play(&mut runner);
                internal_pulses(&mut runner, 7);
                let playing = setups(&runner);
                turn_row(&mut runner, &row(field));
                assert_engines_follow(&runner, field);
                let waits = change_at != "step";
                assert_eq!(setups(&runner) == playing, waits, "{change_at} {field}");
                // A setting that waits stays with the player's, also as another row turns.
                turn_row(&mut runner, &row("pitch.xSteps"));
                assert_engines_follow(&runner, "a row turned while another waits");
                for pulse in 0..100 {
                    internal_pulses(&mut runner, 1);
                    assert_engines_follow(&runner, &format!("{field} on pulse {pulse}"));
                }
                assert_ne!(setups(&runner)[layer].0, playing[layer].0, "{field}");
                turn_row(&mut runner, &row(field));
                runner.send(HostMessage::TransportStop).unwrap();
                assert_engines_follow(&runner, "a Stop before the change landed");
            }
        }
    }
}

#[test]
fn picks_stamps_and_loads_reach_every_engine() {
    let fresh = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert_engines_follow(&fresh, "construction");
    let mut runner = two_layers();
    for layer in LAYERS {
        for behavior in platform_core::list_native_behavior_ids() {
            runner.select_layer_behavior(layer, behavior).unwrap();
            assert_engines_follow(&runner, behavior);
        }
        runner.select_layer_behavior(layer, "keys").unwrap();
        runner.restart_layer(layer).unwrap();
        assert_engines_follow(&runner, "a restart");
        let before = setups(&runner);
        runner.select_note_set(layer, "dorian").unwrap();
        assert_ne!(setups(&runner), before);
        assert_engines_follow(&runner, "a note set");
        set_menu_enum(
            &mut runner,
            &format!("layers.{layer}.link.pitch.mode"),
            "stamp",
        );
        let before = setups(&runner);
        runner.handle_note_stamp_grid_press(layer, 3, 4);
        assert_ne!(setups(&runner), before);
        assert_engines_follow(&runner, "a note stamp");
        runner.handle_delay_stamp_grid_press(layer, 3, 4);
        assert_engines_follow(&runner, "a Delay Stamp");
    }
    for (index, kind) in InstrumentType::ALL.iter().enumerate() {
        runner.change_instrument_type(index % INSTRUMENT_COUNT, *kind);
        assert_engines_follow(&runner, "an instrument type");
    }
    for mode in PLAY_PAGES.map(|page| page.mode) {
        open_page(&mut runner, mode);
        for (x, y) in [(0, 0), (1, 2), (3, 2), (6, 0), (7, 7)] {
            grid_tap(&mut runner, x, y);
            assert_engines_follow(&runner, "a Play page press");
        }
    }

    let edited = runner.config_payload();
    let patch = runner.patch_payload().unwrap();
    let mut loads = two_layers();
    let before = setups(&loads);
    loads.apply_config_payload(edited).unwrap();
    assert_ne!(setups(&loads), before);
    assert_engines_follow(&loads, "a config load");
    let mut loads = two_layers();
    loads.apply_patch_payload_preserving_device(patch).unwrap();
    assert_ne!(setups(&loads), before);
    assert_engines_follow(&loads, "a patch load");
    loads.select_active_layer(5).unwrap();
    assert_engines_follow(&loads, "a layer switch");
    loads.apply_factory_payload().unwrap();
    assert_engines_follow(&loads, "the factory patch");
    loads.clear_patch_state().unwrap();
    assert_engines_follow(&loads, "the empty patch");
}

/// One step that moves three settings of a Link hands its engine one setup, for each layer they
/// are on, and what moves no Link hands over none.
#[test]
fn a_step_hands_a_moved_link_over_once_and_steps_presses_and_keys_none() {
    for layer in LAYERS {
        let mut runner = two_layers();
        let row = |field: &str| format!("layers.{layer}.link.{field}");
        for (target, field) in [
            ("param:0:x:0", "pitch.xSteps"),
            ("param:0:x:1", "pitch.ySteps"),
            ("param:0:y:0", "pitch.startingNote"),
        ] {
            press_key(&mut runner, &format!("{target}.{}", row(field)));
        }
        runner.active_play_mode = ActivePlayMode::None;
        grid_tap(&mut runner, 1, 1);
        let before = runner.layers[layer].engine.mapping_config().clone();
        runner.layer_link_refreshes = 0;
        grid_tap(&mut runner, 6, 6);
        let after = runner.layers[layer].engine.mapping_config();
        assert_ne!(before.column_step_degrees, after.column_step_degrees);
        assert_ne!(before.row_step_degrees, after.row_step_degrees);
        assert_ne!(before.starting_midi_note, after.starting_midi_note);
        assert_eq!(runner.layer_link_refreshes, 1);
    }

    let mut runner = two_layers();
    runner.midi.notes_in = true;
    press_play(&mut runner);
    runner.layer_link_refreshes = 0;
    for pulse in 0..96 {
        internal_pulses(&mut runner, 1);
        grid_tap(&mut runner, pulse % 8, pulse / 8 % 8);
        for status in [0x92, 0x82] {
            send_note(&mut runner, [status, 60, 100]);
        }
    }
    assert_eq!(runner.layer_link_refreshes, 0);
}

/// A Root that moves the pitches of a `none` layer ends the key held on it at the layer's next
/// step, whether the layer is selected or not.
#[test]
fn a_root_moved_on_a_none_layer_ends_its_held_key_at_its_next_step() {
    for selected in [2, 0] {
        let mut runner = keyboard_runner("keys");
        runner.select_layer_behavior(2, "none").unwrap();
        runner.select_active_layer(selected).unwrap();
        runner.instruments[2].kind = InstrumentType::Synth;
        runner.instruments[2].midi_enabled = false;
        runner.instruments[2].note_behavior = NoteBehavior::Hold;
        runner.select_note_set(2, "major").unwrap();
        map_cc(&mut runner, 0, "layers.2.link.pitch.root");
        press_play(&mut runner);
        let step = runner.step_pulses_for_layer(2);
        internal_pulses(&mut runner, 2 * step + 1);
        send_note(&mut runner, [0x92, 60, 100]);
        assert_eq!(runner.held_keys.held(2), [60]);

        send_cc(&mut runner, 1, 40);
        assert_ne!(runner.layers[2].link.root, "C");
        let stepped = runner.transport.layer_clocks[2].behavior.ticks;
        let (mut pulses, mut played) = (0, Vec::new());
        while runner.transport.layer_clocks[2].behavior.ticks == stepped {
            assert_eq!(played, [], "L{} selected", selected + 1);
            played = audio(&internal_pulses(&mut runner, 1));
            pulses += 1;
        }
        let off = MusicalEvent::NoteOff {
            channel: 2,
            note: 60,
        };
        assert_eq!(played, [off], "L{} selected", selected + 1);
        assert!(pulses > 1);
        assert!(runner.held_keys.held(2).is_empty());
    }
}
