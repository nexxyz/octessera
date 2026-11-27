//! A One-Shot Synth, FM, Plucked or MIDI Inst. holds each Link note for its Gate, in ms or as a
//! note value at the tempo the note starts at; a held Arp keeps its own Length.

use super::*;
use platform_core::{MusicalEvent, TriggerAction};

fn keys_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner
}

fn held_arp_runner() -> NativeRunner {
    let mut runner = keys_runner();
    runner.layers[0].link.arp.mode = ArpMode::ChordStrike;
    runner.layers[0].link.arp.source = ArpSource::Held;
    runner
}

fn grid(runner: &mut NativeRunner, kind: &str, x: usize, y: usize) -> Vec<(u8, Option<u32>)> {
    let messages = device_input(runner, json!({ "type": kind, "x": x, "y": y }));
    routed_events(&messages, false)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn {
                note, duration_ms, ..
            } => Some((note, duration_ms)),
            _ => None,
        })
        .collect()
}

fn pitches(notes: &[(u8, Option<u32>)]) -> Vec<u8> {
    let mut pitches: Vec<u8> = notes.iter().map(|(note, _)| *note).collect();
    pitches.sort_unstable();
    pitches
}

fn pick(runner: &mut NativeRunner, key: &str, value: &str) {
    runner.menu.rebuild(runner.menu_config());
    assert!(runner.menu.set_enum_value_for_key(key, value), "{key}");
    runner.apply_or_schedule_menu_key(key).unwrap();
    runner.menu.rebuild(runner.menu_config());
}

#[test]
pub(crate) fn a_one_shot_note_holds_the_gate_its_instrument_menu_row_shows() {
    let mut runner = keys_runner();
    assert_eq!(runner.instruments[0].kind, InstrumentType::Synth);
    runner.menu.rebuild(runner.menu_config());
    assert!(runner.menu.focus_item_key("instruments.0.gateMs"));
    runner.menu.state.editing = true;
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 2, "id": "main" }),
    );
    runner.menu.state.editing = false;
    assert_eq!(runner.instruments[0].gate.ms, 200);

    let pressed = grid(&mut runner, "grid_press", 0, 3);
    assert!(matches!(pressed[..], [(_, Some(200))]), "{pressed:?}");
}

#[test]
fn a_note_gate_follows_the_tempo_each_note_starts_at() {
    let mut runner = keys_runner();
    pick(&mut runner, "instruments.0.gateMode", "note");
    assert!(runner.menu.item_for_key("instruments.0.gateMs").is_none());
    pick(&mut runner, "instruments.0.gateNote", "1/8");

    let at_120 = grid(&mut runner, "grid_press", 0, 3);
    grid(&mut runner, "grid_release", 0, 3);
    runner.transport.bpm = 60.0;
    let at_60 = grid(&mut runner, "grid_press", 0, 3);
    assert!(matches!(at_120[..], [(_, Some(250))]), "{at_120:?}");
    assert!(matches!(at_60[..], [(_, Some(500))]), "{at_60:?}");

    pick(&mut runner, "instruments.0.gateMode", "ms");
    assert!(runner.menu.item_for_key("instruments.0.gateNote").is_none());
    assert!(runner.menu.item_for_key("instruments.0.gateMs").is_some());
}

/// Drum and Sampler play their samples out and Hold notes last until their release, so only a
/// One-Shot pitched instrument shows the Gate rows.
#[test]
fn only_a_one_shot_synth_fm_plucked_or_midi_inst_shows_the_gate_rows() {
    let mut runner = keys_runner();
    for (kind, shown) in [
        (InstrumentType::Synth, true),
        (InstrumentType::Fm, true),
        (InstrumentType::Pluck, true),
        (InstrumentType::Midi, true),
        (InstrumentType::Drum, false),
        (InstrumentType::Sampler, false),
        (InstrumentType::MidiDrum, false),
    ] {
        runner.instruments[0].kind = kind;
        runner.menu.rebuild(runner.menu_config());
        assert_eq!(
            runner.menu.item_for_key("instruments.0.gateMode").is_some(),
            shown,
            "{kind:?}"
        );
    }
    runner.instruments[0].kind = InstrumentType::Synth;
    pick(&mut runner, "instruments.0.noteBehavior", "hold");
    assert!(runner.menu.item_for_key("instruments.0.gateMode").is_none());
    let pressed = grid(&mut runner, "grid_press", 0, 3);
    assert!(matches!(pressed[..], [(_, None)]), "{pressed:?}");
}

/// Turning Gate Mode or Note Mode on the device swaps the Gate rows in place.
#[test]
fn a_gate_mode_or_note_mode_turn_swaps_the_gate_rows_in_place() {
    let mut runner = keys_runner();
    let turn = |runner: &mut NativeRunner, key: &str| {
        assert!(runner.menu.focus_item_key(key), "{key}");
        runner.menu.state.editing = true;
        device_input(
            runner,
            json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
        );
        runner.menu.state.editing = false;
    };
    turn(&mut runner, "instruments.0.gateMode");
    assert!(runner.instruments[0].gate.by_note);
    assert!(runner.menu.item_for_key("instruments.0.gateNote").is_some());
    assert!(runner.menu.item_for_key("instruments.0.gateMs").is_none());
    turn(&mut runner, "instruments.0.noteBehavior");
    assert_eq!(runner.instruments[0].note_behavior, NoteBehavior::Hold);
    assert!(runner.menu.item_for_key("instruments.0.gateMode").is_none());
    assert!(runner.menu.item_for_key("instruments.0.noteOff").is_none());
}

#[test]
fn the_gate_saves_with_the_patch() {
    let mut runner = keys_runner();
    pick(&mut runner, "instruments.0.gateMode", "note");
    pick(&mut runner, "instruments.0.gateNote", "1/4");
    let payload = runner.config_payload();
    let instrument = &payload["runtimeConfig"]["instruments"][0];
    assert_eq!(instrument["gateMode"], "note");
    assert_eq!(instrument["gateNote"], "1/4");
    assert_eq!(instrument["gateMs"], 150);
    let mut restored = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    restored.apply_config_payload(payload).unwrap();
    assert_eq!(restored.instruments[0].gate, runner.instruments[0].gate);
}

/// A press waiting for its On Delay on a Hold Synth or MIDI Inst. that turns One-Shot lands as a
/// One-Shot note, held for the slot's Gate, so the press struck twice and let go once leaves
/// no note sounding.
#[test]
fn a_waiting_press_landing_on_a_slot_gone_one_shot_plays_its_gate() {
    for (kind, midi) in [(InstrumentType::Synth, false), (InstrumentType::Midi, true)] {
        let mut runner = keys_runner();
        runner.test_set_midi_enabled(true);
        runner.instruments[0].kind = kind;
        runner.instruments[0].midi_enabled = true;
        runner.instruments[0].note_behavior = NoteBehavior::Hold;
        runner.instruments[0].gate.ms = 300;
        runner.sync_engine_runtime_config();
        for (input, delay) in [("grid_press", 1), ("grid_release", 1), ("grid_press", 2)] {
            runner.layers[0].link.activate_timing.delay_steps = delay;
            device_input(&mut runner, json!({ "type": input, "x": 0, "y": 3 }));
        }
        runner.instruments[0].note_behavior = NoteBehavior::Oneshot;
        runner.sync_engine_runtime_config();
        let mut landed = Vec::new();
        for _ in 0..2 {
            let messages = runner
                .send(HostMessage::TransportPulseStep {
                    pulses: runner.step_pulses_for_layer(0),
                    source: SyncSource::Internal,
                    at_ppqn_pulse: None,
                    request_snapshot: Some(false),
                })
                .unwrap();
            landed.extend(routed_events(&messages, midi));
        }
        landed.extend(routed_events(
            &device_input(
                &mut runner,
                json!({ "type": "grid_release", "x": 0, "y": 3 }),
            ),
            midi,
        ));
        let lengths = landed
            .iter()
            .filter_map(|event| match event {
                MusicalEvent::NoteOn { duration_ms, .. } => Some(*duration_ms),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(lengths, [Some(300), Some(300)], "{kind:?}: {landed:?}");
    }
}

/// A press waiting for its On Delay on a One-Shot Synth that turns Hold lands as a held note, with
/// no Gate, until its tile's release.
#[test]
fn a_waiting_press_landing_on_a_slot_gone_hold_holds_until_its_release() {
    let mut runner = keys_runner();
    runner.instruments[0].note_behavior = NoteBehavior::Oneshot;
    runner.instruments[0].gate.ms = 300;
    runner.sync_engine_runtime_config();
    runner.layers[0].link.activate_timing.delay_steps = 1;
    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 3 }));
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.sync_engine_runtime_config();
    let messages = runner
        .send(HostMessage::TransportPulseStep {
            pulses: runner.step_pulses_for_layer(0),
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        })
        .unwrap();
    let landed = routed_events(&messages, false);
    assert!(
        matches!(
            landed[..],
            [MusicalEvent::NoteOn {
                duration_ms: None,
                ..
            }]
        ),
        "{landed:?}"
    );
    assert_eq!(runner.held_keys.held_count(), 1, "it holds");
    let released = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 0, "y": 3 }),
    );
    assert!(
        matches!(
            routed_events(&released, false)[..],
            [MusicalEvent::NoteOff { .. }]
        ),
        "{released:?}"
    );
    assert_eq!(runner.held_keys.held_count(), 0);
}

/// A Notes In key on a One-Shot Synth or MIDI Inst. plays the Gate like any One-Shot note; its
/// key-up cuts the note only with Note Off at cut, and lets the key up either way.
#[test]
fn a_notes_in_key_on_a_one_shot_pitched_slot_plays_its_gate() {
    use super::midi_note_in::{
        audio, keyboard_runner, midi, note_off, note_on, send_note, MIDI_OUT_CHANNEL, MIDI_SLOT,
    };
    let mut runner = keyboard_runner("keys");
    runner.instruments[0].note_behavior = NoteBehavior::Oneshot;
    let midi_slot = &mut runner.instruments[MIDI_SLOT];
    midi_slot.note_behavior = NoteBehavior::Oneshot;
    midi_slot.gate.ms = 300;

    let synth = send_note(&mut runner, [0x90, 60, 100]);
    assert_eq!(audio(&synth), vec![note_on(0, 60, 100, Some(150))]);
    assert!(audio(&send_note(&mut runner, [0x80, 60, 0])).is_empty());
    assert!(runner.keyboard_notes.is_empty(), "the key is up");

    let forwarded = send_note(&mut runner, [0x92, 62, 90]);
    assert_eq!(
        midi(&forwarded),
        vec![note_on(MIDI_OUT_CHANNEL, 62, 90, Some(300))]
    );
    assert!(midi(&send_note(&mut runner, [0x82, 62, 0])).is_empty());

    runner.instruments[MIDI_SLOT].note_off_cuts = true;
    send_note(&mut runner, [0x92, 62, 90]);
    assert_eq!(
        midi(&send_note(&mut runner, [0x82, 62, 0])),
        vec![note_off(MIDI_OUT_CHANNEL, 62)],
        "with Note Off at cut the key-up ends the note early"
    );
    assert!(runner.keyboard_notes.is_empty());
}

#[test]
pub(crate) fn a_held_arp_on_a_one_shot_instrument_plays_the_keys_down() {
    let mut runner = held_arp_runner();

    let first = grid(&mut runner, "grid_press", 0, 1);
    assert_eq!(first.len(), 1, "{first:?}");
    let second = grid(&mut runner, "grid_press", 0, 3);
    assert_eq!(second.len(), 2, "both lit tiles play: {second:?}");
    assert!(second.iter().any(|(note, _)| *note == first[0].0));

    grid(&mut runner, "grid_release", 0, 1);
    let third = grid(&mut runner, "grid_press", 0, 5);
    assert_eq!(third.len(), 2, "a released key stops playing: {third:?}");
    assert!(third.iter().all(|(note, _)| *note != first[0].0));
}

/// With Off set to none no note-off comes, so the key stays down on the Arp's list.
#[test]
pub(crate) fn a_key_stays_on_the_held_arp_until_a_note_off_lets_it_up() {
    let mut runner = held_arp_runner();
    runner.layers[0].link.deactivate_action = TriggerAction::None;
    runner.refresh_active_mapping_config();

    let first = grid(&mut runner, "grid_press", 0, 1);
    grid(&mut runner, "grid_release", 0, 1);
    let second = grid(&mut runner, "grid_press", 0, 3);
    assert_eq!(second.len(), 2, "{second:?}");
    assert!(second.iter().any(|(note, _)| *note == first[0].0));
}

#[test]
pub(crate) fn two_tiles_on_one_pitch_press_one_arp_key_that_the_first_release_lets_up() {
    let mut runner = held_arp_runner();

    let shared = grid(&mut runner, "grid_press", 0, 3);
    let both = grid(&mut runner, "grid_press", 2, 3);
    assert_eq!(pitches(&both), pitches(&shared), "one key per pitch");
    grid(&mut runner, "grid_release", 0, 3);
    let after = grid(&mut runner, "grid_press", 0, 5);
    assert_eq!(after.len(), 1, "{after:?}");
    assert!(after.iter().all(|(note, _)| *note != shared[0].0));
}

#[test]
pub(crate) fn muting_the_layer_or_stopping_forgets_its_arp_keys() {
    let mut runner = held_arp_runner();
    grid(&mut runner, "grid_press", 0, 1);
    assert_eq!(runner.link_arp.keys[0].len(), 1);
    runner.toggle_layer_trigger_gate(0);
    assert!(runner.link_arp.keys[0].is_empty());

    runner.toggle_layer_trigger_gate(0);
    grid(&mut runner, "grid_press", 0, 3);
    assert_eq!(runner.link_arp.keys[0].len(), 1);
    runner.reset_transport_position();
    assert!(runner.link_arp.keys[0].is_empty());
}
