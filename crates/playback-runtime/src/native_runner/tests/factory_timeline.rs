use super::midi_note_in::{audio, note_off, note_on, send_note};
use super::*;
use platform_core::MusicalEvent;

const PULSES: u32 = 8 * 96;

/// What `payload` plays for its first eight bars after Play: one line per sounding pulse,
/// `+slot.note.velocity.length` for a note-on (`h` for held), `-slot.note` for a note-off, `t` for
/// a tile hit, `m` for the MIDI lane and `@` for a swing offset.
pub(crate) fn timeline(payload: Value, midi: bool) -> String {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_config_payload(payload).unwrap();
    if midi {
        runner.test_set_midi_enabled(true);
    }
    runner.skip_startup_splash();
    runner.send(HostMessage::TransportStop).unwrap();
    let play = device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    let mut lines = Vec::new();
    push_line(&mut lines, 0, &play);
    for pulse in 1..=PULSES {
        let messages = internal_pulses(&mut runner, 1);
        push_line(&mut lines, pulse, &messages);
    }
    lines.join("\n") + "\n"
}

pub(crate) fn factory_timeline() -> String {
    timeline(crate::pi_default_config(), false)
}

/// The factory patch with swing, its Sequencer bass moved to hold slot 4 (a held scan), its first
/// Sequencer on a one-shot MIDI slot at MIDI Velocity 77 and its Life layer's Stays On striking
/// notes on hold slot 3 every step while its On and Off stay on the Synth, so Life's Offs never
/// reach slot 3 and its Stays On notes stay held.
pub(crate) fn factory_variant_timeline() -> String {
    let mut payload = crate::pi_default_config();
    let config = &mut payload["runtimeConfig"];
    config["transport"]["swingA"] = json!(5);
    config["transport"]["swingB"] = json!(3);
    for slot in [3, 4] {
        config["instruments"][slot]["noteBehavior"] = json!("hold");
    }
    let midi = &mut config["instruments"][7];
    midi["type"] = json!("midi");
    midi["midi"] = json!({ "channel": 8, "enabled": true, "velocity": 77 });
    midi["gateMs"] = json!(200);
    for mapping in ["activate", "deactivate", "stable"] {
        config["layers"][1]["link"]["mapping"][mapping]["slot"] = json!(7);
        config["layers"][3]["link"]["mapping"][mapping]["slot"] = json!(4);
    }
    let stable = &mut config["layers"][0]["link"]["mapping"]["stable"];
    stable["slot"] = json!(3);
    stable["action"] = json!("note_on");
    timeline(payload, true)
}

pub(crate) fn push_line(lines: &mut Vec<String>, pulse: u32, messages: &[RunnerMessage]) {
    let mut words = Vec::new();
    for message in messages {
        match message {
            RunnerMessage::MusicalEvents { events } => words.extend(events.iter().map(word)),
            RunnerMessage::MidiEvents { events } => {
                words.extend(events.iter().map(|event| format!("m{}", word(event))));
            }
            RunnerMessage::PadEvents { events } => {
                words.extend(events.iter().map(|event| match event {
                    PadEvent::Hit(hit) => format!(
                        "t{}.{}.{}.{}.{}",
                        hit.instrument_slot, hit.voice, hit.pad, hit.pitch_cents, hit.velocity
                    ),
                    PadEvent::Release {
                        instrument_slot,
                        voice,
                        pad,
                    } => format!("t{instrument_slot}.{voice}.{pad}.off"),
                }));
            }
            RunnerMessage::SequencedOffset { nanos } => words.push(format!("@{nanos}")),
            _ => {}
        }
    }
    if !words.is_empty() {
        lines.push(format!("{pulse}: {}", words.join(" ")));
    }
}

fn word(event: &MusicalEvent) -> String {
    match event {
        MusicalEvent::NoteOn {
            channel,
            note,
            velocity,
            duration_ms,
        } => {
            let length = duration_ms.map_or_else(|| "h".to_string(), |ms| ms.to_string());
            format!("+{channel}.{note}.{velocity}.{length}")
        }
        MusicalEvent::NoteOff { channel, note } => format!("-{channel}.{note}"),
        MusicalEvent::Cc {
            channel,
            controller,
            value,
        } => format!("c{channel}.{controller}.{value}"),
    }
}

/// Fails unless a timeline matches its pin, naming the first line that differs as it plays now
/// and as pinned, so a change can be judged line by line rather than by re-pinning it whole.
pub(super) fn assert_pinned(actual: &str, expected: &str) {
    let first_difference = actual
        .lines()
        .zip(expected.lines())
        .position(|(actual, expected)| actual != expected)
        .unwrap_or(actual.lines().count().min(expected.lines().count()));
    assert!(
        actual == expected,
        "first differing line {first_difference} of {} vs {}:
  now:    {:?}
  pinned: {:?}",
        actual.lines().count(),
        expected.lines().count(),
        actual.lines().nth(first_difference),
        expected.lines().nth(first_difference),
    );
}

/// The factory patch is the first thing anyone hears. An engine change that moves one of its
/// notes, lengths or releases has to show up here and be judged by ear before the pin moves.
#[test]
pub(crate) fn the_factory_patch_plays_its_pinned_timeline() {
    assert_pinned(
        &factory_timeline(),
        include_str!("fixtures/factory_timeline.txt"),
    );
}

/// Pins the held-note paths the factory patch itself leaves unused: a held scan, Hold on another
/// instrument than Off, a MIDI one-shot slot and swing.
#[test]
pub(crate) fn the_factory_variant_plays_its_pinned_timeline() {
    assert_pinned(
        &factory_variant_timeline(),
        include_str!("fixtures/factory_variant_timeline.txt"),
    );
}

/// The factory patch's Keys layer is a keyboard over the whole grid: each tile to the right is the
/// next semitone and each grid row goes on where the one below it stopped, from C2 to D#7, with C4
/// at the left of the fourth grid row. A MIDI key on channel 7 presses the same tile.
#[test]
fn the_factory_keys_layer_plays_a_semitone_a_tile_by_hand_and_by_keyboard() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(crate::pi_default_config())
        .unwrap();
    runner.test_set_midi_enabled(true);
    runner.active_layer_index = 6;
    for tile in 0..GRID_WIDTH * GRID_HEIGHT {
        let (x, y) = (tile % GRID_WIDTH, tile / GRID_WIDTH);
        let note = 36 + tile as u8;
        let presses = [note_on(6, note, 96, None)];
        let releases = [note_off(6, note)];
        let down = device_input(&mut runner, json!({ "type": "grid_press", "x": x, "y": y }));
        let up = device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": x, "y": y }),
        );
        assert_eq!(audio(&down), presses, "tile {x},{y}");
        assert_eq!(audio(&up), releases, "tile {x},{y}");
        assert_eq!(audio(&send_note(&mut runner, [0x96, note, 96])), presses);
        assert_eq!(audio(&send_note(&mut runner, [0x86, note, 0])), releases);
    }
}
