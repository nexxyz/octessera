//! A bound control sweeps the choices its setting offers now, not those of when it was bound.

use super::*;
use crate::native_menu::NativeMenuValue;
use crate::native_runner::binding_payload::param_binding_from_payload;
use crate::native_runner::tests::in_place_menu_actions::press_key;
use crate::native_runner::tests::midi_note_in::keyboard_runner;
use crate::native_runner::tests::wheels::send;

const LISTEN_TO: &str = "layers.0.build.listenTo";
const DRUM_VOICE: &str = "instruments.0.drum.voice";
const DEPTH: &str = "mixer.buses.0.slot1.chorus.depthMs";
const BASE: &str = "mixer.buses.0.slot1.chorus.baseMs";
const CC: u8 = 20;

pub(super) fn set_enum(runner: &mut NativeRunner, key: &str, value: &str) {
    runner.catch_up_menu();
    assert!(runner.menu.set_enum_value_for_key(key, value), "{key}");
    runner.apply_or_schedule_menu_key(key).unwrap();
}

fn set_number(runner: &mut NativeRunner, key: &str, value: i32) {
    runner.catch_up_menu();
    assert!(runner.menu.set_number_value_for_key(key, value), "{key}");
    runner.apply_or_schedule_menu_key(key).unwrap();
}

/// The controls that sweep a bound setting.
#[derive(Clone, Copy, Debug)]
pub(super) enum Control {
    WheelSlot,
    CcIn,
    PlayX,
    Fader,
}

/// L1 runs `behavior`, with `key` picked in CC In 1's picker and bound to `control`.
pub(super) fn bound(
    behavior: &str,
    prepare: impl Fn(&mut NativeRunner),
    control: Control,
    key: &str,
) -> NativeRunner {
    let mut runner = keyboard_runner("keys");
    runner.select_layer_behavior(0, behavior).unwrap();
    prepare(&mut runner);
    runner.rebuild_menu();
    press_key(&mut runner, &format!("midiCc.0.target.{key}"));
    runner.midi_cc_mappings[0].cc = CC;
    let binding = runner.midi_cc_mappings[0].target.take();
    assert!(binding.is_some(), "{key}");
    *match control {
        Control::WheelSlot => &mut runner.layers[0]
            .param_mods
            .slots_mut(ModulationAxis::ModWheel)[0],
        Control::CcIn => &mut runner.midi_cc_mappings[0].target,
        Control::PlayX => &mut runner.xy.x_binding,
        Control::Fader => &mut runner.faders.sliders[0][0],
    } = binding;
    runner
}

/// Moves `control` to its top or its bottom.
pub(super) fn sweep(runner: &mut NativeRunner, control: Control, top: bool) {
    let value = if top { 127 } else { 0 };
    match control {
        Control::WheelSlot => drop(send(runner, &[0xB0, 1, value])),
        Control::CcIn => drop(send(runner, &[0xB0, CC, value])),
        Control::PlayX => {
            runner.set_xy_runtime_sources_forced([f32::from(u8::from(top)), 0.0]);
            runner.process_dirty_modulation_step(true).unwrap();
        }
        Control::Fader => {
            runner.handle_play_faders_press(0, if top { GRID_HEIGHT - 1 } else { 0 });
        }
    }
    runner.catch_up_menu();
}

/// Every control bound to `key` with `prepare` reaches `low` and `high` once `change` is made.
fn assert_swept(
    behavior: &str,
    prepare: impl Fn(&mut NativeRunner),
    change: impl Fn(&mut NativeRunner),
    (key, low, high): (&str, &str, &str),
) {
    for control in [
        Control::WheelSlot,
        Control::CcIn,
        Control::PlayX,
        Control::Fader,
    ] {
        let mut runner = bound(behavior, &prepare, control, key);
        change(&mut runner);
        for (top, end) in [(true, high), (false, low), (true, high)] {
            sweep(&mut runner, control, top);
            assert_eq!(
                runner.menu_row_value(key).as_deref(),
                Some(end),
                "{control:?}"
            );
        }
    }
}

#[test]
fn a_bound_listen_to_reaches_both_ends_of_what_the_behavior_picked_since_offers() {
    for (first, then, top) in [
        ("volumes", "spectrum", "B4"),
        ("spectrum", "volumes", "buses"),
        ("volumes", "waveform", "B4"),
    ] {
        let pick = |runner: &mut NativeRunner| {
            runner.select_layer_behavior(0, then).unwrap();
        };
        assert_swept(first, |_| {}, pick, (LISTEN_TO, "off", top));

        let mut runner = bound(first, |_| {}, Control::CcIn, LISTEN_TO);
        runner.aux_bindings[0] = Some(NativeAuxBinding {
            turn_key: Some(LISTEN_TO.into()),
            press_action: None,
        });
        pick(&mut runner);
        for (delta, end) in [(-1, "off"), (1, top)] {
            for _ in 0..16 {
                device_input(
                    &mut runner,
                    json!({ "type": "encoder_turn", "id": "aux1", "delta": delta }),
                );
            }
            assert_eq!(runner.menu_row_value(LISTEN_TO).as_deref(), Some(end));
        }
    }
}

#[test]
fn a_binding_saved_with_the_other_behaviors_choices_sweeps_the_ones_offered() {
    let mut runner = bound("volumes", |_| {}, Control::CcIn, LISTEN_TO);
    runner.select_layer_behavior(0, "spectrum").unwrap();
    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded
        .apply_config_payload(runner.config_payload())
        .unwrap();
    loaded.test_set_midi_enabled(true);
    for (top, end) in [(true, "B4"), (false, "off")] {
        sweep(&mut loaded, Control::CcIn, top);
        assert_eq!(loaded.menu_row_value(LISTEN_TO).as_deref(), Some(end));
    }
}

#[test]
fn a_pick_starts_listen_to_afresh_though_a_wheel_rests_on_it() {
    let mut runner = bound("volumes", |_| {}, Control::WheelSlot, LISTEN_TO);
    sweep(&mut runner, Control::WheelSlot, true);
    runner.select_layer_behavior(0, "spectrum").unwrap();
    runner.toggle_bus_mute(0);
    runner.catch_up_menu();
    let shown = |runner: &NativeRunner| runner.menu_row_value(LISTEN_TO);
    assert_eq!(shown(&runner).as_deref(), Some("master"));
    sweep(&mut runner, Control::WheelSlot, false);
    assert_eq!(shown(&runner).as_deref(), Some("off"));
}

#[test]
fn a_pick_keeps_the_link_rows_it_sets_though_a_control_rests_on_them() {
    for (row, first, then, top, set) in [
        ("scanMode", "keys", "sequencer", false, "scanning"),
        ("scanMode", "sequencer", "keys", true, "none"),
        ("scanAxis", "keys", "sequencer", false, "columns"),
        ("scanDirection", "keys", "life", true, "forward"),
        ("notePreview", "life", "keys", true, "false"),
        ("notePreview", "keys", "life", false, "true"),
    ] {
        let key = format!("layers.0.link.{row}");
        let value = |runner: &NativeRunner| {
            runner.config_payload()["runtimeConfig"]["layers"][0]["link"][row].clone()
        };
        let text = |value: Value| value.as_str().map_or(value.to_string(), str::to_owned);
        for control in [Control::WheelSlot, Control::CcIn] {
            let scanning = |runner: &mut NativeRunner| {
                runner.layers[0].link.scan_mode = ScanMode::Scanning;
            };
            let mut runner = bound(first, scanning, control, &key);
            sweep(&mut runner, control, top);
            let held = value(&runner);
            runner.select_layer_behavior(0, then).unwrap();
            runner.toggle_bus_mute(0);
            let label = format!("{row} from {first} to {then} by {control:?}");
            assert_eq!(text(value(&runner)), set, "{label}");
            assert_ne!(text(held.clone()), set, "{label}");
            sweep(&mut runner, control, !top);
            sweep(&mut runner, control, top);
            assert_eq!(value(&runner), held, "{label}, moved again");
        }
    }
}

#[test]
fn a_bound_drum_voice_reaches_a_voice_whose_sound_changed() {
    let drum = |runner: &mut NativeRunner| {
        assert!(runner.change_instrument_type(0, InstrumentType::Drum));
    };
    let swap_sounds = |runner: &mut NativeRunner| {
        for (voice, sound) in [("V8: Rim", "kick"), ("V1: Kick", "rim")] {
            runner.menu.set_enum_value_for_key(DRUM_VOICE, voice);
            runner.apply_or_schedule_menu_key(DRUM_VOICE).unwrap();
            let index = runner.drum_selected_voices[0];
            let key = format!("instruments.0.drum.voices.{index}.sound");
            set_enum(runner, &key, sound);
        }
    };
    let ends = (DRUM_VOICE, "V1: Rim", "V8: Kick");
    assert_swept("keys", drum, swap_sounds, ends);
}

fn chorus(base_ms: f64) -> impl Fn(&mut NativeRunner) {
    move |runner| {
        runner.fx_buses[0].slots[0].fx_type = "chorus".into();
        runner.fx_buses[0].slots[0].params = json!({
            "mixPct": 50, "rateHz": 0.8, "depthMs": 5.0, "baseMs": base_ms, "feedback": 0.0
        });
    }
}

#[test]
fn a_bound_depth_goes_as_far_as_the_base_set_since_leaves_it() {
    for (bound_at, base, top) in [(80.0, 100, "400"), (10.0, 800, "200")] {
        let move_base = |runner: &mut NativeRunner| set_number(runner, BASE, base);
        assert_swept("keys", chorus(bound_at), move_base, (DEPTH, "0", top));
    }
}

#[test]
fn a_depth_held_at_its_top_follows_the_top_as_the_base_moves() {
    let depth = |runner: &NativeRunner| runner.fx_buses[0].slots[0].params["depthMs"].clone();
    let mut runner = bound("keys", chorus(80.0), Control::WheelSlot, DEPTH);
    sweep(&mut runner, Control::WheelSlot, true);
    assert_eq!(depth(&runner), json!(20.0));
    set_number(&mut runner, BASE, 100);
    assert_eq!(depth(&runner), json!(40.0), "after a menu edit of Base");
    press_key(&mut runner, &format!("midiCc.0.target.{BASE}"));
    sweep(&mut runner, Control::CcIn, true);
    assert_eq!(depth(&runner), json!(20.0), "after a mapped move of Base");
}

#[test]
fn a_depth_bound_or_saved_at_a_long_base_keeps_its_whole_range() {
    let runner = bound("keys", chorus(80.0), Control::CcIn, DEPTH);
    let binding = runner.midi_cc_mappings[0].target.as_ref().unwrap();
    assert_eq!(binding.max, Some(400));
    let saved = json!({ "key": DEPTH, "kind": "number", "min": 0, "max": 200, "userMax": 150 });
    let loaded = param_binding_from_payload(&saved).unwrap();
    assert_eq!((loaded.max, loaded.user_max), (Some(400), Some(150)));
}

#[test]
fn a_bound_gate_starts_where_the_type_picked_since_starts_it() {
    const GATE: &str = "instruments.0.gateMs";
    for (first, then, low) in [
        (InstrumentType::Midi, InstrumentType::Synth, "0"),
        (InstrumentType::Synth, InstrumentType::Midi, "10"),
    ] {
        let one_shot = |runner: &mut NativeRunner| {
            runner.change_instrument_type(0, first);
            runner.instruments[0].note_behavior = NoteBehavior::Oneshot;
        };
        let pick = |runner: &mut NativeRunner| {
            assert!(runner.change_instrument_type(0, then));
            runner.rebuild_menu();
        };
        assert_swept("keys", one_shot, pick, (GATE, low, "2000"));
    }
    let saved = json!({ "key": GATE, "kind": "number", "min": 10, "max": 2000, "userMax": 500 });
    let loaded = param_binding_from_payload(&saved).unwrap();
    assert_eq!((loaded.min, loaded.user_max), (Some(0), Some(500)));
}

/// Every row a picker offers, bound with one setup and swept with another: a new row whose
/// choices follow another setting shows up here.
#[test]
fn every_bound_row_sweeps_what_it_offers_after_the_settings_around_it_change() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let kinds = InstrumentType::ALL;
    for (index, kind) in kinds.into_iter().enumerate().take(INSTRUMENT_COUNT) {
        runner.change_instrument_type(index, kind);
    }
    for (bus, fx_type) in ["chorus", "flanger", "vibrato", "duck"]
        .into_iter()
        .enumerate()
    {
        set_enum(
            &mut runner,
            &format!("mixer.buses.{bus}.slot1.type"),
            fx_type,
        );
    }
    runner.select_layer_behavior(0, "volumes").unwrap();
    let mut bound = Vec::new();
    runner.rebuild_menu();
    offered_bindings(
        &runner.menu.item_for_key("midiCc.0.target").unwrap(),
        &mut bound,
    );

    runner.select_layer_behavior(0, "spectrum").unwrap();
    let drum = kinds.iter().position(|kind| *kind == InstrumentType::Drum);
    let sound = format!("instruments.{}.drum.voices.0.sound", drum.unwrap());
    set_enum(&mut runner, &sound, "clap");
    for (bus, fx_type) in ["chorus", "flanger", "vibrato"].into_iter().enumerate() {
        let base = format!("mixer.buses.{bus}.slot1.{fx_type}.baseMs");
        set_number(&mut runner, &base, 790);
    }
    runner.rebuild_menu();

    let compared = assert_offered_as_shown(&runner, &bound);
    assert!(compared > 500, "{compared}");

    for (index, kind) in kinds.into_iter().rev().enumerate().take(INSTRUMENT_COUNT) {
        runner.change_instrument_type(index, kind);
    }
    runner.rebuild_menu();
    let compared = assert_offered_as_shown(&runner, &bound);
    assert!(compared > 500, "{compared}");
}

/// How many of the `bound` rows the menu shows now, each offering its binding what it shows.
fn assert_offered_as_shown(
    runner: &NativeRunner,
    bound: &[crate::native_menu::NativeParamBinding],
) -> usize {
    let mut compared = 0;
    for spec in bound {
        let Some(row) = runner.menu.item_for_key(&spec.key) else {
            continue;
        };
        let binding = stored_binding(spec.clone());
        let offered = runner.binding_as_offered(&binding);
        match row.value {
            NativeMenuValue::Enum { options, .. } => {
                assert_eq!(offered.options, options, "{}", binding.key);
            }
            NativeMenuValue::Number { min, max, .. } => {
                let range = (Some(min), Some(max));
                assert_eq!((offered.min, offered.max), range, "{}", binding.key);
            }
            _ => {}
        }
        compared += 1;
    }
    compared
}
