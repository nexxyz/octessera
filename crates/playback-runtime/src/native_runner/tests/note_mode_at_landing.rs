//! A press holds its key, takes its Gate and obeys Note Off as its slot is when the press lands,
//! however the slot came to be that way: a clone, a reset, a modulated type or a menu edit.

use super::in_place_menu_actions::confirm_key;
use super::*;

fn keys_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner
}

/// Points layer 1's rows at `slot`, presses a tile and returns the length of the note it sounded
/// and the keys the slot holds down after.
fn press_on(runner: &mut NativeRunner, slot: usize) -> (Option<Option<u32>>, Vec<u8>) {
    let link = &mut runner.layers[0].link;
    link.activate_slot = slot;
    link.stable_slot = slot;
    link.deactivate_slot = slot;
    let mapping = runner.mapping_config_for_layer(0);
    runner.layers[0].engine.set_mapping_config(mapping);
    let messages = device_input(runner, json!({ "type": "grid_press", "x": 0, "y": 3 }));
    let length = routed_events(&messages, false)
        .into_iter()
        .find_map(|event| match event {
            MusicalEvent::NoteOn { duration_ms, .. } => Some(duration_ms),
            _ => None,
        });
    (length, runner.held_keys.held(slot as u8))
}

fn hold_synth(runner: &mut NativeRunner, slot: usize) {
    runner.instruments[slot].kind = InstrumentType::Synth;
    runner.instruments[slot].note_behavior = NoteBehavior::Hold;
    runner.sync_engine_runtime_config();
}

#[test]
fn a_hold_synth_cloned_into_an_empty_slot_holds_its_keys_there() {
    let mut runner = keys_runner();
    hold_synth(&mut runner, 0);
    for slot in 1..INSTRUMENT_COUNT {
        runner.instruments[slot].kind = InstrumentType::None;
    }
    runner.sync_engine_runtime_config();
    runner.menu.rebuild(runner.menu_config());
    confirm_key(&mut runner, "instruments.0.clone");
    assert_eq!(runner.instruments[1].kind, InstrumentType::Synth);

    let (length, held) = press_on(&mut runner, 1);
    assert_eq!(length, Some(None), "a held note");
    assert_eq!(held.len(), 1, "the clone holds the key");
}

#[test]
fn a_reset_slot_played_again_as_a_synth_plays_one_shot_notes() {
    let mut runner = keys_runner();
    hold_synth(&mut runner, 0);
    runner.menu.rebuild(runner.menu_config());
    confirm_key(&mut runner, "instruments.0.reset");
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.instruments[0].gate.ms = 300;

    let (length, held) = press_on(&mut runner, 0);
    assert_eq!(length, Some(Some(300)), "a One-Shot note with its Gate");
    assert!(held.is_empty(), "no key held down");
}

/// A Drum whose Note Mode is Hold, modulated into a Synth, holds its keys.
#[test]
fn a_modulated_type_decides_whether_the_slot_holds_its_keys() {
    let mut runner = keys_runner();
    runner.instruments[3].kind = InstrumentType::Drum;
    runner.instruments[3].note_behavior = NoteBehavior::Hold;
    runner.sync_engine_runtime_config();
    runner.layers[0].param_mods.x[0] = Some(NativeParamBinding {
        key: "instruments.3.type".into(),
        label: Some("Type".into()),
        kind: "enum".into(),
        min: None,
        max: None,
        step: None,
        user_min: None,
        user_max: None,
        options: vec!["drum".into(), "synth".into()],
        invert: false,
    });
    runner.apply_runtime_modulation(
        &[platform_core::TileTriggerIntent {
            x: 7,
            y: 0,
            degree: 0,
            kind: platform_core::TileTriggerKind::Activate,
        }],
        0,
    );
    runner.layers[0].param_mods.x[0] = None;
    assert_eq!(runner.instruments[3].kind, InstrumentType::Synth);

    let (length, held) = press_on(&mut runner, 3);
    assert_eq!(length, Some(None), "a held note");
    assert_eq!(held.len(), 1, "the Hold Synth holds the key");
}

/// A press routed while its slot was Hold, landing after the slot turned One-Shot with Note Off
/// at `ignore`, plays out its Gate: its tile's Off ends the key but not the note.
#[test]
fn a_waiting_press_landing_on_a_slot_gone_one_shot_ignoring_offs_is_not_cut() {
    let mut runner = keys_runner();
    hold_synth(&mut runner, 0);
    runner.layers[0].link.activate_timing.delay_steps = 1;
    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 3 }));
    runner.instruments[0].note_behavior = NoteBehavior::Oneshot;
    runner.instruments[0].note_off_cuts = false;
    runner.sync_engine_runtime_config();
    runner
        .send(HostMessage::TransportPulseStep {
            pulses: runner.step_pulses_for_layer(0),
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        })
        .unwrap();
    let released = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 0, "y": 3 }),
    );
    let offs = routed_events(&released, false)
        .into_iter()
        .filter(|event| matches!(event, MusicalEvent::NoteOff { .. }))
        .count();
    assert_eq!(offs, 0, "the Off leaves the note to play out: {released:?}");
}
