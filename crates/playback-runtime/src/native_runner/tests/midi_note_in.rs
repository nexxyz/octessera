use super::device_config_apply::{board_runner, reload_system_payload, save_setting_payload};
use super::in_place_menu_actions::{confirm_key, press_key};
use super::*;
use crate::native_help::resolve_native_help;
use crate::{MidiControlChange, MidiNote};

pub(super) const NOTES_IN: &str = "midi.notesIn";
pub(super) const MIDI_SLOT: usize = 2;
pub(super) const MIDI_OUT_CHANNEL: u8 = 5;

/// The note of tile 0 on `keyboard_runner`'s layers, each next tile a semitone up.
pub(super) const LOWEST_KEY: u8 = 36;

/// Layer 1 on `behavior` and the others on Keys, each layer on the instrument of its number, with a
/// tile for every key from C2 up.
pub(super) fn keyboard_runner(behavior: &str) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: behavior.into(),
        behavior_config: if behavior == "looper" {
            json!({ "mode": "overdub", "lengthSteps": 2 })
        } else {
            Value::Null
        },
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.test_set_midi_enabled(true);
    runner.midi.notes_thru = true;
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.instruments[MIDI_SLOT].kind = InstrumentType::Midi;
    runner.instruments[MIDI_SLOT].note_behavior = NoteBehavior::Hold;
    runner.instruments[MIDI_SLOT].midi_enabled = true;
    runner.instruments[MIDI_SLOT].midi_channel = MIDI_OUT_CHANNEL + 1;
    for layer in 0..LAYER_COUNT {
        if layer > 0 {
            runner.layers[layer].behavior_id = "keys".into();
            runner
                .replace_layer_engine_with_config(layer, NativeBehavior::Keys, json!({}), None)
                .unwrap();
        }
        let link = &mut runner.layers[layer].link;
        link.scale = "chromatic".into();
        (link.lowest_note, link.starting_note, link.highest_note) = (0, LOWEST_KEY, 127);
        (link.x.pitch_steps, link.y.pitch_steps) = (1, GRID_WIDTH as i32);
    }
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    runner
}

impl NativeRunner {
    /// The keyboard keys down on a tile, as (channel, note).
    pub(super) fn keyboard_keys(&self) -> Vec<(u8, u8)> {
        (0..LAYER_COUNT)
            .flat_map(|layer| {
                self.tile_holders
                    .keys_down(layer)
                    .map(move |key| (layer as u8, key.0))
            })
            .collect()
    }
}

pub(super) fn send_note(runner: &mut NativeRunner, bytes: [u8; 3]) -> Vec<RunnerMessage> {
    runner
        .send(MidiNote::parse(&bytes).expect("a note").into())
        .unwrap()
}

pub(super) fn audio(messages: &[RunnerMessage]) -> Vec<MusicalEvent> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => Some(events.clone()),
            _ => None,
        })
        .flatten()
        .filter(|event| {
            !matches!(
                event,
                MusicalEvent::Cc {
                    controller: realtime_engine::synth::MIRROR_BEND_MSB
                        | realtime_engine::synth::MIRROR_BEND_LSB,
                    ..
                }
            )
        })
        .collect()
}

pub(super) fn midi(messages: &[RunnerMessage]) -> Vec<MusicalEvent> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::MidiEvents { events } => Some(events.clone()),
            _ => None,
        })
        .flatten()
        .filter(|event| !matches!(event, MusicalEvent::Cc { .. }))
        .collect()
}

pub(super) fn note_on(
    channel: u8,
    note: u8,
    velocity: u8,
    duration_ms: Option<u32>,
) -> MusicalEvent {
    MusicalEvent::NoteOn {
        channel,
        note,
        velocity,
        duration_ms,
    }
}

pub(super) fn note_off(channel: u8, note: u8) -> MusicalEvent {
    MusicalEvent::NoteOff { channel, note }
}

/// Holds C4 on I1 (synth) and D4 on I3 (MIDI Inst. on channel 6).
fn hold_two_notes(runner: &mut NativeRunner) {
    send_note(runner, [0x90, 60, 100]);
    send_note(runner, [0x92, 62, 90]);
}

fn assert_both_released(messages: &[RunnerMessage]) {
    assert!(audio(messages).contains(&note_off(0, 60)), "{messages:?}");
    assert!(
        midi(messages).contains(&note_off(MIDI_OUT_CHANNEL, 62)),
        "{messages:?}"
    );
}

fn assert_key_releases_stay_silent(runner: &mut NativeRunner) {
    let messages = send_note(runner, [0x80, 60, 0]);
    assert!(audio(&messages).is_empty());
    let messages = send_note(runner, [0x82, 62, 0]);
    assert!(midi(&messages).is_empty());
}

#[test]
fn channel_one_plays_slot_one_live_with_its_velocity_and_channel_nine_is_ignored() {
    let mut runner = keyboard_runner("keys");

    let messages = send_note(&mut runner, [0x90, 60, 77]);
    assert_eq!(audio(&messages), vec![note_on(0, 60, 77, None)]);
    let messages = send_note(&mut runner, [0x80, 60, 40]);
    assert_eq!(audio(&messages), vec![note_off(0, 60)]);
    let messages = send_note(&mut runner, [0x90, 61, 0]);
    assert!(
        audio(&messages).is_empty(),
        "velocity 0 without a held note"
    );

    let messages = send_note(&mut runner, [0x91, 64, 20]);
    assert_eq!(
        audio(&messages),
        vec![note_on(1, 64, 20, Some(150))],
        "a one-shot slot plays its Gate"
    );
    let messages = send_note(&mut runner, [0x81, 64, 0]);
    assert!(
        audio(&messages).is_empty(),
        "with Note Off at ignore the key-up cuts nothing"
    );

    for status in [0x98, 0x9F] {
        let messages = send_note(&mut runner, [status, 60, 100]);
        assert!(audio(&messages).is_empty() && midi(&messages).is_empty());
    }
}

#[test]
fn a_midi_instrument_slot_plays_the_key_on_its_own_channel() {
    let mut runner = keyboard_runner("keys");

    let messages = send_note(&mut runner, [0x92, 62, 96]);
    assert!(audio(&messages).is_empty());
    assert_eq!(
        midi(&messages),
        vec![note_on(MIDI_OUT_CHANNEL, 62, 100, None)],
        "the slot's Velocity, as a finger at the usual 96 plays it"
    );
    let messages = send_note(&mut runner, [0x82, 62, 0]);
    assert_eq!(midi(&messages), vec![note_off(MIDI_OUT_CHANNEL, 62)]);

    runner.instruments[MIDI_SLOT].midi_enabled = false;
    let messages = send_note(&mut runner, [0x92, 62, 90]);
    assert!(
        midi(&messages).is_empty(),
        "a disabled MIDI Inst. stays quiet"
    );
}

#[test]
fn a_drum_slot_plays_the_voice_with_that_general_midi_note() {
    let mut runner = keyboard_runner("keys");
    runner.instruments[3].kind = InstrumentType::Drum;
    let voice = 1;
    let gm_note = drum_config::drum_voice_midi_note(&runner.instruments[3].drum_config, voice);
    assign_drum_pads(
        &mut runner.instruments[3],
        json!([{ "x": 4, "y": 2, "voice": voice }]),
    );

    let hit = |messages: Vec<RunnerMessage>| {
        let hits = pad_hits(&messages);
        assert_eq!(hits.len(), 1);
        (hits[0].instrument_slot, hits[0].voice, hits[0].velocity)
    };
    let key = hit(send_note(&mut runner, [0x93, gm_note, 96]));
    assert_eq!((key.0, key.1), (3, voice));
    let louder = hit(send_note(&mut runner, [0x93, gm_note, 127]));
    assert!(louder.2 > key.2, "{louder:?} over {key:?}");
    runner.select_active_layer(3).unwrap();
    let finger = json!({ "type": "grid_press", "x": 4, "y": 2 });
    assert_eq!(hit(device_input(&mut runner, finger)), key, "as a finger");
}

/// Stop releases the keyboard's keys still down, forwarded MIDI ones included, and their key-ups
/// end nothing.
#[test]
fn stop_releases_held_keyboard_notes() {
    let mut runner = keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    hold_two_notes(&mut runner);

    let messages = runner.send(HostMessage::TransportStop).unwrap();

    assert_both_released(&messages);
    assert_key_releases_stay_silent(&mut runner);
}

#[test]
fn panic_releases_held_keyboard_notes() {
    let mut runner = keyboard_runner("keys");
    hold_two_notes(&mut runner);

    let messages = confirm_key(&mut runner, "midi.panic");

    assert_both_released(&messages);
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects.contains(&RuntimePlatformEffect::MidiPanic)
    )));
    assert_key_releases_stay_silent(&mut runner);
}

#[test]
fn a_patch_load_releases_held_keyboard_notes() {
    let mut runner = keyboard_runner("keys");
    hold_two_notes(&mut runner);
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["transport"]["bpm"] = json!(97);

    runner.apply_config_payload(payload).unwrap();
    let messages = runner.messages_without_snapshot().unwrap();

    assert_both_released(&messages);
    assert_key_releases_stay_silent(&mut runner);
}

#[test]
fn reloading_the_running_patch_releases_each_held_key_once() {
    let mut runner = keyboard_runner("keys");
    runner.config_revision = 0;
    hold_two_notes(&mut runner);
    let patch = split_system_patch_documents(&runner.config_payload())
        .unwrap()
        .patch;

    runner.apply_patch_payload_preserving_device(patch).unwrap();
    let messages = runner.messages_without_snapshot().unwrap();

    assert_both_released(&messages);
    assert_eq!(midi(&messages).len(), 1, "{:?}", midi(&messages));
    assert_eq!(runner.held_keys.held_count(), 0);
    assert_key_releases_stay_silent(&mut runner);
}

#[test]
fn a_patch_load_ends_each_held_midi_instrument_note_exactly_once() {
    let mut runner = keyboard_runner("keys");
    let held = [60, 64, 67];
    for note in held {
        send_note(&mut runner, [0x92, note, 90]);
    }
    let payload = runner.config_payload();

    runner.apply_config_payload(payload).unwrap();
    let mut messages = runner.messages_without_snapshot().unwrap();
    messages.extend(runner.send(HostMessage::TransportStop).unwrap());

    let offs = midi(&messages);
    for note in held {
        let ends = offs
            .iter()
            .filter(|event| **event == note_off(MIDI_OUT_CHANNEL, note))
            .count();
        assert_eq!(ends, 1, "note {note}: {offs:?}");
    }
    assert_eq!(offs.len(), held.len(), "{offs:?}");
    for note in held {
        let messages = send_note(&mut runner, [0x82, note, 0]);
        assert!(midi(&messages).is_empty(), "note {note} was left held");
    }
}

#[test]
fn notes_in_off_ignores_notes_and_switching_it_off_releases_held_ones() {
    let mut runner = keyboard_runner("keys");
    assert_eq!(runner.menu.value_for_key(NOTES_IN).as_deref(), Some("true"));
    hold_two_notes(&mut runner);

    assert!(runner.menu.set_bool_value_for_key(NOTES_IN, false));
    runner.apply_or_schedule_menu_key(NOTES_IN).unwrap();
    assert!(!runner.midi.notes_in);
    let messages = runner.messages_without_snapshot().unwrap();
    assert_both_released(&messages);

    let messages = send_note(&mut runner, [0x90, 60, 100]);
    assert!(audio(&messages).is_empty());
    let messages = send_note(&mut runner, [0x92, 62, 100]);
    assert!(midi(&messages).is_empty());

    runner.midi.notes_in = true;
    runner.test_set_midi_enabled(false);
    let messages = send_note(&mut runner, [0x90, 60, 100]);
    assert!(
        audio(&messages).is_empty(),
        "MIDI Active off ignores notes too"
    );
}

#[test]
fn notes_leave_cc_learn_waiting_for_its_control_change() {
    let mut runner = keyboard_runner("keys");
    press_key(&mut runner, "midiCc.0.learn");

    send_note(&mut runner, [0x90, 60, 100]);
    assert!(runner.midi_cc_learn.is_some());

    runner
        .send(MidiControlChange::parse(&[0xB1, 71, 5]).unwrap().into())
        .unwrap();
    assert!(runner.midi_cc_learn.is_none());
    assert_eq!(
        (
            runner.midi_cc_mappings[0].cc,
            runner.midi_cc_mappings[0].channel
        ),
        (71, 2)
    );
}

/// The notes a press of each tile plays on a Keys layer with the same Link, lowest index
/// first.
pub(super) fn tile_notes() -> Vec<u8> {
    let mut runner = keyboard_runner("keys");
    (0..GRID_WIDTH * GRID_HEIGHT)
        .map(|index| {
            let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
            let pressed =
                device_input(&mut runner, json!({ "type": "grid_press", "x": x, "y": y }));
            device_input(
                &mut runner,
                json!({ "type": "grid_release", "x": x, "y": y }),
            );
            audio(&pressed)
                .into_iter()
                .find_map(|event| match event {
                    MusicalEvent::NoteOn { note, .. } => Some(note),
                    _ => None,
                })
                .expect("every tile plays a note")
        })
        .collect()
}

pub(super) fn recorded_events(runner: &NativeRunner, layer: usize) -> Vec<Value> {
    let state = runner.layers[layer].engine.serialized_state().unwrap();
    state["steps"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|step| step.as_array().unwrap().clone())
        .collect()
}

pub(super) fn playing_looper() -> NativeRunner {
    let mut runner = keyboard_runner("looper");
    press_play(&mut runner);
    runner
}

/// Stops, then presses Play, and returns what Play sent.
pub(super) fn press_play(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    runner.send(HostMessage::TransportStop).unwrap();
    let messages = device_input(runner, json!({ "type": "button_s", "pressed": true }));
    assert_eq!(runner.transport.transport, RuntimeTransportState::Playing);
    messages
}

#[test]
fn notes_in_row_shows_its_help_and_survives_a_system_save() {
    let mut runner = board_runner(false);
    assert!(runner.menu.focus_item_key(NOTES_IN));
    assert_eq!(runner.menu.current_label(), Some("Notes In"));
    let help = resolve_native_help(&runner.menu.current_help_target().unwrap()).unwrap();
    assert_eq!(help.title, "Notes In");

    let saved = save_setting_payload(&mut runner, NOTES_IN, -1, "notes-in-save");
    assert_eq!(saved["runtimeConfig"]["midi"]["notesIn"], false);

    let reloaded = reload_system_payload(saved);
    assert!(!reloaded.midi.notes_in);
    assert_eq!(
        reloaded.menu.value_for_key(NOTES_IN).as_deref(),
        Some("false")
    );
}
