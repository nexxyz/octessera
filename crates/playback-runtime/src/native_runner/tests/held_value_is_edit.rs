use super::in_place_menu_actions::press_key;
use super::*;
use crate::native_runner::modulation::source::ModulationSourceId;
use crate::{MidiControlChange, MidiControlChangeBatch};

const INTERVAL: &str = "layers.0.build.life.randomTickInterval";
const CUTOFF: &str = "instruments.0.synth.filter.cutoffHz";

fn factory_runner() -> NativeRunner {
    let documents = split_system_patch_documents(&crate::pi_default_config()).unwrap();
    let mut runner = super::system_boot_load::booted_runner(
        super::system_boot_load::board_config(),
        documents.system,
        documents.patch,
    );
    runner.test_set_midi_enabled(true);
    runner.xy.smoothing_ms = 0;
    runner
}

/// Sends `value` on the controller number CC In slot `slot` listens to, or raw `cc` 121.
fn send_cc(runner: &mut NativeRunner, slot: usize, value: u8) -> Vec<RunnerMessage> {
    let cc = runner
        .midi_cc_mappings
        .get(slot)
        .map_or(121, |mapping| mapping.cc);
    let mut batch = MidiControlChangeBatch::default();
    batch.push(MidiControlChange::parse(&[0xB0, cc, value]).unwrap());
    let messages = batch
        .into_iter()
        .flat_map(|change| runner.send(change.into()).unwrap())
        .collect();
    runner.catch_up_menu();
    messages
}

fn interval(runner: &NativeRunner) -> Value {
    runner.layers[0].behavior_config["randomTickInterval"].clone()
}

fn cutoff(runner: &NativeRunner) -> Value {
    runner.capture_config_snapshot().into_payload()["runtimeConfig"]["instruments"][0]["synth"]
        ["filter"]["cutoffHz"]
        .clone()
}

/// The cutoffs `messages` send the engine.
fn sent_cutoffs(messages: Vec<RunnerMessage>) -> Vec<f64> {
    messages
        .into_iter()
        .flat_map(|message| match message {
            RunnerMessage::AudioCommands { commands } => commands,
            _ => Vec::new(),
        })
        .filter_map(|command| match command {
            RuntimeAudioCommand::SetVoiceParam {
                instrument_slot: 0,
                param,
                value,
                ..
            } if param == voice_param("synth.filter.cutoffHz") => Some(f64::from(value)),
            _ => None,
        })
        .collect()
}

fn engine_interval(runner: &NativeRunner) -> Value {
    runner.layers[0].engine.serialized_state().unwrap()["randomTickInterval"].clone()
}

fn save_and_load(runner: &mut NativeRunner) {
    let payload = runner.capture_config_snapshot().into_payload();
    runner.apply_config_payload(payload).unwrap();
}

/// CC1 on Life's Interval and CC2 on the synth cutoff, both moved off their patch values.
fn cc_held_runner() -> (NativeRunner, Value, Value) {
    let mut runner = factory_runner();
    press_key(&mut runner, &format!("midiCc.0.target.{INTERVAL}"));
    press_key(&mut runner, &format!("midiCc.1.target.{CUTOFF}"));
    let (interval_before, cutoff_before) = (interval(&runner), cutoff(&runner));
    send_cc(&mut runner, 0, 100);
    let moved = send_cc(&mut runner, 1, 21);
    let held = (interval(&runner), cutoff(&runner));
    assert_ne!(held.0, interval_before);
    assert_ne!(held.1, cutoff_before);
    let heard = *sent_cutoffs(moved).last().unwrap();
    assert_eq!(
        heard,
        held.1.as_f64().unwrap(),
        "the engine plays what is saved"
    );
    assert_eq!(engine_interval(&runner), held.0);
    (runner, held.0, held.1)
}

#[test]
fn a_cc_held_behavior_setting_and_cutoff_survive_save_and_load() {
    let (mut runner, interval_held, cutoff_held) = cc_held_runner();

    save_and_load(&mut runner);
    assert_eq!(interval(&runner), interval_held);
    assert_eq!(engine_interval(&runner), interval_held);
    assert_eq!(cutoff(&runner), cutoff_held);
}

#[test]
fn unbinding_or_reset_all_controllers_leaves_the_held_values() {
    let (mut runner, interval_held, cutoff_held) = cc_held_runner();

    runner
        .execute_menu_action(NativeMenuAction::ClearParamBinding {
            target: "midiCc.0.target".into(),
        })
        .unwrap();
    assert!(!runner
        .modulation_process
        .has_source(ModulationSourceId::midi_cc(0).unwrap()));
    let mut sent = runner.messages_without_snapshot().unwrap();
    sent.extend(send_cc(&mut runner, usize::MAX, 0));
    assert!(!runner
        .modulation_process
        .has_source(ModulationSourceId::midi_cc(1).unwrap()));
    assert_eq!(interval(&runner), interval_held);
    assert_eq!(engine_interval(&runner), interval_held);
    assert_eq!(cutoff(&runner), cutoff_held);
    assert!(sent_cutoffs(sent)
        .iter()
        .all(|sent| *sent == cutoff_held.as_f64().unwrap()));
    save_and_load(&mut runner);
    assert_eq!(interval(&runner), interval_held);
    assert_eq!(cutoff(&runner), cutoff_held);
}

#[test]
fn a_sample_held_xy_on_a_behavior_setting_survives_save_and_load() {
    let mut runner = factory_runner();
    runner.xy.release = "sample-hold".into();
    press_key(&mut runner, &format!("xy:x.{INTERVAL}"));
    runner.active_play_mode = ActivePlayMode::Page(PlayMode::Xy);
    let before = interval(&runner);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 6, "y": 0 }));
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 6, "y": 0 }),
    );
    let held = interval(&runner);
    assert_ne!(held, before);

    save_and_load(&mut runner);
    assert_eq!(interval(&runner), held);
}

#[test]
fn a_layer_axis_on_a_behavior_setting_survives_save_and_load() {
    let mut runner = factory_runner();
    runner.layers[0].param_mods.slots_mut(ModulationAxis::Y)[0] = Some(NativeParamBinding {
        key: INTERVAL.into(),
        label: None,
        kind: "number".into(),
        min: Some(0),
        max: Some(63),
        step: Some(1),
        user_min: Some(10),
        user_max: Some(20),
        options: Vec::new(),
        invert: false,
    });
    for pressed in [true, false] {
        device_input(
            &mut runner,
            json!({ "type": "button_s", "pressed": pressed }),
        );
    }
    for _ in 0..64 {
        internal_pulses(&mut runner, 6);
        if interval(&runner).as_i64().unwrap() >= 10 {
            break;
        }
    }
    let held = interval(&runner);
    assert!(held.as_i64().unwrap() >= 10, "the Y slot never applied");

    save_and_load(&mut runner);
    assert_eq!(interval(&runner), held);
}

#[test]
fn an_lfo_on_a_held_cutoff_glides_between_steps_over_the_saved_step() {
    let (mut runner, _, cutoff_held) = cc_held_runner();
    super::tempo_lfo::lfo_on(&mut runner, CUTOFF, "1/4", 30);
    for pressed in [true, false] {
        device_input(
            &mut runner,
            json!({ "type": "button_s", "pressed": pressed }),
        );
    }
    let mut sent = Vec::new();
    for _ in 0..48 {
        sent.extend(sent_cutoffs(super::tempo_lfo::pulse(&mut runner)));
    }

    assert!(sent.iter().any(|hz| hz.fract() != 0.0), "{sent:?}");
    assert_eq!(cutoff(&runner), cutoff_held);
    save_and_load(&mut runner);
    assert_eq!(cutoff(&runner), cutoff_held);
}
