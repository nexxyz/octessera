//! A keyboard key on a Drum layer records as long as it is held, as a finger on its pad's tile
//! does, whatever the Drum's Note Off plays.

use super::super::midi_note_in::{playing_looper, send_note, tile_notes};
use super::*;

/// The General MIDI note of the kit's second voice, which the pad on tile 0 plays.
fn key(runner: &NativeRunner) -> u8 {
    drum_config::drum_voice_midi_note(&runner.instruments[0].drum_config, 1)
}

fn drum_looper(note_off_cuts: bool) -> NativeRunner {
    let mut runner = playing_looper();
    runner.instruments[0].kind = InstrumentType::Drum;
    runner.instruments[0].note_off_cuts = note_off_cuts;
    assign_drum_pads(
        &mut runner.instruments[0],
        json!([{ "x": 0, "y": 0, "voice": 1 }]),
    );
    runner
        .edit_menu_key("layers.0.build.looper.lengthSteps", 6)
        .unwrap();
    assert_eq!(runner.active_layer().behavior_config["lengthSteps"], 8);
    runner
}

/// Presses (`down`) or lets up tile 0 with a finger or with the key of its pad.
fn play(runner: &mut NativeRunner, finger: bool, down: bool) -> Vec<RunnerMessage> {
    let kind = if down { "grid_press" } else { "grid_release" };
    let note = key(runner);
    match finger {
        true => device_input(runner, json!({ "type": kind, "x": 0, "y": 0 })),
        false => send_note(runner, [if down { 0x90 } else { 0x80 }, note, 96]),
    }
}

/// The recorded events as `<step>:<kind>`.
fn recorded(runner: &NativeRunner) -> Vec<String> {
    let steps = runner.layers[0].engine.serialized_state().unwrap()["steps"].clone();
    let steps = steps.as_array().unwrap().iter().enumerate();
    steps
        .flat_map(|(step, events)| {
            let events = events.as_array().unwrap().iter();
            events.map(move |event| format!("{step}:{}", event["kind"].as_str().unwrap()))
        })
        .collect()
}

fn pedal(runner: &mut NativeRunner, value: u8) {
    let change = crate::MidiControlChange::parse(&[0xB0, 64, value]).unwrap();
    runner.send(change.into()).unwrap();
}

/// Held for three steps, the key records its press and, three steps later, its release; the loop
/// plays it that long, and Note Off decides whether the release cuts the hit or lets it ring out.
#[test]
fn a_held_drum_key_records_and_replays_its_length() {
    for cuts in [false, true] {
        for finger in [false, true] {
            let at = format!("cuts {cuts}, finger {finger}");
            let mut runner = drum_looper(cuts);
            internal_pulses(&mut runner, 12);
            assert_eq!(pad_hits(&play(&mut runner, finger, true)).len(), 1, "{at}");
            let held = internal_pulses(&mut runner, 36);
            assert!(pad_events(&held).is_empty(), "{at}: {held:?}");
            let up = play(&mut runner, finger, false);
            assert_eq!(pad_releases(&up).len(), usize::from(cuts), "{at}");
            assert_eq!(recorded(&runner), ["1:press", "4:release"], "{at}");

            internal_pulses(&mut runner, 48);
            let struck = internal_pulses(&mut runner, 12);
            assert_eq!(pad_hits(&struck).len(), 1, "{at}: {struck:?}");
            let ringing = internal_pulses(&mut runner, 24);
            assert!(pad_events(&ringing).is_empty(), "{at}: {ringing:?}");
            let released = internal_pulses(&mut runner, 12);
            assert!(pad_hits(&released).is_empty(), "{at}: {released:?}");
            assert_eq!(pad_releases(&released).len(), usize::from(cuts), "{at}");
        }
    }
}

/// Punching out with the key down records its release then, as for a finger; Stop lets the key up
/// and records it, as for a Synth's key. Neither key-up after records more.
#[test]
fn punch_out_and_stop_end_a_held_drum_keys_recording() {
    let recorded_until = |end: fn(&mut NativeRunner), finger: bool, kind: InstrumentType| {
        let mut runner = drum_looper(false);
        let note = if kind == InstrumentType::Drum {
            key(&runner)
        } else {
            tile_notes()[0]
        };
        runner.instruments[0].kind = kind;
        internal_pulses(&mut runner, 12);
        if finger {
            play(&mut runner, true, true);
        } else {
            send_note(&mut runner, [0x90, note, 96]);
        }
        internal_pulses(&mut runner, 24);
        end(&mut runner);
        let ended = recorded(&runner);
        if finger {
            play(&mut runner, true, false);
        } else {
            send_note(&mut runner, [0x80, note, 0]);
        }
        assert_eq!(recorded(&runner), ended);
        ended
    };
    let punch_out = |runner: &mut NativeRunner| {
        super::super::in_place_menu_actions::press_key(runner, "layers.0.build.looper.toggleMode");
        assert_eq!(looper_mode_and_step(runner).0, "play");
    };
    let stop = |runner: &mut NativeRunner| {
        runner.send(HostMessage::TransportStop).unwrap();
    };
    let punched = recorded_until(punch_out, false, InstrumentType::Drum);
    assert_eq!(punched, ["1:press", "3:release"]);
    assert_eq!(
        punched,
        recorded_until(punch_out, true, InstrumentType::Drum)
    );
    let stopped = recorded_until(stop, false, InstrumentType::Drum);
    assert_eq!(stopped.len(), 2, "{stopped:?}");
    assert_eq!(stopped, recorded_until(stop, false, InstrumentType::Synth));
}

/// The pedal keeps a Drum key's tile down like any other, so the recorded release is the pedal's.
#[test]
fn a_drum_key_let_up_under_the_pedal_records_its_release_as_the_pedal_comes_up() {
    let mut runner = drum_looper(true);
    pedal(&mut runner, 127);
    internal_pulses(&mut runner, 12);
    play(&mut runner, false, true);
    internal_pulses(&mut runner, 24);
    play(&mut runner, false, false);
    internal_pulses(&mut runner, 12);
    pedal(&mut runner, 0);
    assert_eq!(recorded(&runner), ["1:press", "4:release"]);
}

/// Another layer selected, another Tile On instrument and a type change all leave the key's tile
/// down until its key-up, as a finger's: its press gets one release.
#[test]
fn a_drum_key_released_after_a_change_records_one_release() {
    for change in ["layer", "tile on inst", "type"] {
        let mut runner = drum_looper(false);
        internal_pulses(&mut runner, 12);
        let note = key(&runner);
        play(&mut runner, false, true);
        internal_pulses(&mut runner, 24);
        match change {
            "layer" => runner.select_active_layer(1).unwrap(),
            "tile on inst" => runner
                .edit_menu_key("layers.0.link.mapping.activate.slot", 1)
                .unwrap(),
            _ => runner.edit_menu_key("instruments.0.type", 1).unwrap(),
        };
        assert_eq!(recorded(&runner), ["1:press"], "{change}");
        send_note(&mut runner, [0x80, note, 0]);
        assert_eq!(recorded(&runner), ["1:press", "3:release"], "{change}");
        internal_pulses(&mut runner, 12);
        assert!(runner.keyboard_keys().is_empty(), "{change}");
    }
}
