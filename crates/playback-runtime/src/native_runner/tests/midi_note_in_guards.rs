use super::device_config_apply::{board_runner, save_setting_payload};
use super::midi_note_in::{
    audio, keyboard_runner, midi, note_off, playing_looper, recorded_events, send_note, tile_notes,
    NOTES_IN,
};
use super::*;
use crate::native_runner::midi_drum::NativeMidiDrumPad;
use crate::RuntimePlatformRequest;

fn load_system(runner: &mut NativeRunner, payload: Value) {
    let request = RuntimePlatformRequest::new(
        RuntimePlatformEffect::StoreLoadSystem,
        "load-system".into(),
        None,
    );
    runner.register_platform_request(&request);
    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::LoadSystemResult {
                payload: Some(payload),
            }
            .with_identity(request.request_id, request.revision),
        })
        .unwrap();
}

#[test]
fn a_key_held_while_a_system_load_turns_notes_in_off_still_releases() {
    let notes_in_off = save_setting_payload(&mut board_runner(false), NOTES_IN, -1, "save");
    let mut runner = keyboard_runner("keys");
    send_note(&mut runner, [0x90, 60, 100]);

    load_system(&mut runner, notes_in_off);
    assert!(!runner.midi.notes_in);
    let messages = send_note(&mut runner, [0x80, 60, 64]);

    assert!(audio(&messages).contains(&note_off(0, 60)), "{messages:?}");
    let messages = send_note(&mut runner, [0x90, 60, 100]);
    assert!(audio(&messages).is_empty(), "new notes stay ignored");
}

#[test]
fn a_sampler_slot_plays_only_notes_36_to_43() {
    let mut runner = keyboard_runner("keys");
    runner.instruments[0].kind = InstrumentType::Sampler;
    for slot in 0..8 {
        runner.handle_sample_assignment_grid_press(0, slot, slot, 0);
    }

    for outside in [35, 44, 100] {
        let messages = send_note(&mut runner, [0x90, outside, 100]);
        assert!(
            pad_events(&messages).is_empty(),
            "note {outside}: {messages:?}"
        );
        let messages = send_note(&mut runner, [0x80, outside, 64]);
        assert!(
            pad_events(&messages).is_empty(),
            "note {outside}: {messages:?}"
        );
    }
    for inside in [36, 43] {
        let messages = send_note(&mut runner, [0x90, inside, 100]);
        assert_eq!(pad_hits(&messages).len(), 1, "note {inside}");
    }
}

#[test]
fn a_midi_drum_slot_records_its_lowest_tile_stamped_with_the_note() {
    let mut runner = playing_looper();
    runner.instruments[0].kind = InstrumentType::MidiDrum;
    runner.instruments[0].midi_drum.settings.enabled = true;
    let stamp = |x, y, note| NativeMidiDrumPad {
        pad: Pad::of_tile(x, y),
        note,
        velocity: 100,
    };
    runner.instruments[0].midi_drum.assignments =
        vec![stamp(4, 2, 50), stamp(3, 1, 50), stamp(0, 0, 36)];

    let messages = send_note(&mut runner, [0x90, 50, 100]);
    send_note(&mut runner, [0x80, 50, 64]);

    assert!(!midi(&messages).is_empty(), "the note is forwarded");
    let tile = GRID_WIDTH + 3;
    assert_eq!(
        runner.layers[0].engine.serialized_state().unwrap()["steps"],
        json!([
            [{ "tile": tile, "kind": "press", "intensity": 100 }],
            [{ "tile": tile, "kind": "release" }],
        ])
    );

    let mut runner = playing_looper();
    runner.instruments[0].kind = InstrumentType::MidiDrum;
    runner.instruments[0].midi_drum.settings.enabled = true;
    let unstamped = tile_notes()[0];
    runner.instruments[0].midi_drum.assignments = vec![stamp(0, 0, unstamped.wrapping_add(1))];
    send_note(&mut runner, [0x90, unstamped, 100]);
    assert!(
        recorded_events(&runner, 0).is_empty(),
        "a note no tile is stamped with is not recorded, even if the scale would map it"
    );
}

fn recorded_press_tile(runner: &NativeRunner) -> Option<u64> {
    recorded_events(runner, 0)
        .iter()
        .find(|event| event["kind"] == "press")
        .and_then(|event| event["tile"].as_u64())
}

#[test]
fn recording_undoes_the_play_transpose_the_layer_plays_with() {
    let notes = tile_notes();
    let tile = GRID_WIDTH * 3 + 5;
    let note = notes[tile];
    let lowest = notes.iter().position(|played| *played == note).unwrap() as u64;

    for (enabled, played) in [(true, note + 2), (false, note)] {
        let mut runner = playing_looper();
        runner.transpose.offsets[0] = 2;
        runner.transpose.enabled[0] = enabled;
        assert_eq!(
            runner.play_transpose_offset_for_layer(0),
            if enabled { 2 } else { 0 }
        );

        send_note(&mut runner, [0x90, played, 100]);

        assert_eq!(
            recorded_press_tile(&runner),
            Some(lowest),
            "enabled {enabled}"
        );
    }
}

#[test]
fn a_keyboard_note_forwarded_on_its_own_channel_ignores_its_echo() {
    use crate::tests::midi_echo::{dispatch_note, midi_out_runtime};
    use crate::tests::support::FakeHost;
    use std::time::{Duration, Instant};

    for kind in [InstrumentType::Midi, InstrumentType::MidiDrum] {
        let mut runner = keyboard_runner("keys");
        runner.midi.output_id = Some("out".into());
        runner.midi.input_id = Some("out".into());
        let instrument = &mut runner.instruments[0];
        instrument.kind = kind;
        instrument.midi_enabled = true;
        instrument.midi_channel = 1;
        instrument.note_behavior = NoteBehavior::Hold;
        instrument.midi_velocity = platform_core::DEFAULT_TILE_INTENSITY;
        instrument.midi_drum.settings.enabled = true;
        instrument.midi_drum.settings.channel = 1;
        instrument.midi_drum.assignments = vec![NativeMidiDrumPad {
            pad: Pad::of_tile(0, 3),
            note: 60,
            velocity: platform_core::DEFAULT_TILE_INTENSITY,
        }];
        let mut runtime = midi_out_runtime();
        let start = Instant::now();
        let mut host = FakeHost {
            clock: Some(start),
            ..FakeHost::default()
        };
        let at = |host: &mut FakeHost, ms| host.clock = Some(start + Duration::from_millis(ms));
        let sent = |host: &FakeHost| {
            host.midi_messages
                .iter()
                .filter(|bytes| bytes.len() == 3 && bytes[0] & 0xE0 == 0x80)
                .cloned()
                .collect::<Vec<_>>()
        };

        dispatch_note(&mut runtime, &mut runner, &mut host, [0x90, 60, 100]);
        assert_eq!(sent(&host), vec![vec![0x90, 60, 100]], "{kind:?}: forwards");
        at(&mut host, 10);
        dispatch_note(&mut runtime, &mut runner, &mut host, [0x90, 60, 100]);
        assert_eq!(sent(&host).len(), 1, "{kind:?}: its echo is dropped");

        at(&mut host, 20);
        dispatch_note(&mut runtime, &mut runner, &mut host, [0x80, 60, 64]);
        at(&mut host, 22);
        dispatch_note(&mut runtime, &mut runner, &mut host, [0x90, 60, 90]);
        at(&mut host, 25);
        dispatch_note(&mut runtime, &mut runner, &mut host, [0x80, 60, 64]);
        let ups = sent(&host).iter().filter(|bytes| bytes[0] == 0x80).count();
        if kind == InstrumentType::Midi {
            assert_eq!(ups, 2, "a key-up in the window of the sent note-off counts");
        }
        dispatch_note(&mut runtime, &mut runner, &mut host, [0x90, 60, 99]);
        let mut ons = sent(&host);
        ons.retain(|bytes| bytes[0] == 0x90);
        assert_eq!(
            ons,
            [[0x90, 60, 100], [0x90, 60, 90], [0x90, 60, 99]],
            "{kind:?}: another velocity plays"
        );
    }
}

/// A key off the scale plays another note at another velocity, whose echo is dropped all the same;
/// the key repeated fast plays every hit, as its own key-up lets its note's window end early.
#[test]
fn a_key_that_plays_another_note_repeats_fast_through_an_echoing_device() {
    use crate::tests::midi_echo::{dispatch_note, midi_out_runtime};
    use crate::tests::support::FakeHost;
    use std::time::{Duration, Instant};

    let mut runner = keyboard_runner("keys");
    runner.midi.output_id = Some("out".into());
    runner.midi.input_id = Some("out".into());
    let link = &mut runner.layers[0].link;
    (link.scale, link.root) = ("major".into(), "C".into());
    let instrument = &mut runner.instruments[0];
    instrument.kind = InstrumentType::Midi;
    instrument.midi_enabled = true;
    instrument.midi_channel = 1;
    runner.refresh_all_layer_links();
    let mut runtime = midi_out_runtime();
    let start = Instant::now();
    let mut host = FakeHost {
        clock: Some(start),
        ..FakeHost::default()
    };
    let mut at = |host: &mut FakeHost, runner: &mut NativeRunner, ms, bytes| {
        host.clock = Some(start + Duration::from_millis(ms));
        dispatch_note(&mut runtime, runner, host, bytes);
    };
    for hit in 0..8 {
        let from = hit * 60;
        at(&mut host, &mut runner, from, [0x90, 61, 90]);
        at(&mut host, &mut runner, from + 5, [0x90, 60, 93]);
        at(&mut host, &mut runner, from + 30, [0x80, 61, 0]);
        at(&mut host, &mut runner, from + 35, [0x80, 60, 64]);
    }
    let ons = host.midi_messages.iter().filter(|bytes| bytes[0] == 0x90);
    let ons = ons.collect::<Vec<_>>();
    assert_eq!(ons, vec![&vec![0x90, 60, 93]; 8]);
    assert!(runner.held_keys.held(0).is_empty());
}

/// On a Drum with Note Off at cut, a key-up ends only the pad of its own tile: a finger's on
/// another pad sounds on.
#[test]
fn a_drum_key_up_ends_only_its_own_pad() {
    let mut runner = keyboard_runner("keys");
    runner.instruments[0].kind = InstrumentType::Drum;
    runner.instruments[0].note_off_cuts = true;
    assign_drum_pads(
        &mut runner.instruments[0],
        json!([{ "x": 4, "y": 2, "voice": 1 }, { "x": 0, "y": 0, "voice": 0 }]),
    );
    let key = drum_config::drum_voice_midi_note(&runner.instruments[0].drum_config, 0);
    let finger = json!({ "type": "grid_press", "x": 4, "y": 2 });
    assert_eq!(pad_hits(&device_input(&mut runner, finger)).len(), 1);
    send_note(&mut runner, [0x90, key, 100]);
    let released = pad_releases(&send_note(&mut runner, [0x80, key, 64]));
    assert_eq!(released, [(0, 0)]);
}

/// A layer drain that released a held keyboard key lets it up, so the key-up later leaves alone
/// the layer's own note on that key.
#[test]
fn a_key_up_after_a_layer_drain_leaves_the_layers_note_on_that_key() {
    let note = tile_notes()[0];
    let mut runner = keyboard_runner("keys");
    send_note(&mut runner, [0x90, note, 100]);
    runner.drain_layer_owned_notes(0);
    runner.messages_without_snapshot().unwrap();
    let pressed = device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    assert_eq!(audio(&pressed).len(), 1, "{pressed:?}");
    let released = send_note(&mut runner, [0x80, note, 64]);
    assert!(audio(&released).is_empty(), "{released:?}");
    assert_eq!(runner.held_keys.held(0), [note]);
}

/// Punching out with a keyboard key down records its release, as for a grid key, so the loop
/// never plays the recorded press on and on.
#[test]
fn punching_out_with_a_keyboard_key_down_records_its_release() {
    let note = tile_notes()[0];
    let mut runner = playing_looper();
    send_note(&mut runner, [0x90, note, 100]);
    super::in_place_menu_actions::press_key(&mut runner, "layers.0.build.looper.toggleMode");
    send_note(&mut runner, [0x80, note, 64]);
    let kinds = recorded_events(&runner, 0)
        .iter()
        .map(|event| event["kind"].as_str().unwrap().to_string())
        .collect::<Vec<_>>();
    assert_eq!(kinds, ["press", "release"]);
}
