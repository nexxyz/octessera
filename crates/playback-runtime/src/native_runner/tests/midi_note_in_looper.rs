//! Keyboard notes an overdubbing Looper records as the tiles that play them.

use super::in_place_menu_actions::press_key;
use super::looper::looper_mode_and_step;
use super::midi_note_in::{
    audio, note_off, note_on, playing_looper, recorded_events, send_note, tile_notes,
};
use super::*;

#[test]
fn an_overdubbing_looper_for_the_slot_records_the_lowest_tile_that_plays_the_note() {
    let notes = tile_notes();
    let tile = GRID_WIDTH * 3 + 5;
    let note = notes[tile];
    let lowest = notes.iter().position(|played| *played == note).unwrap();
    let mut runner = playing_looper();

    let pressed = send_note(&mut runner, [0x90, note, 100]);
    let released = send_note(&mut runner, [0x80, note, 0]);

    assert_eq!(audio(&pressed), vec![note_on(0, note, 100, None)]);
    assert_eq!(audio(&released), vec![note_off(0, note)]);
    assert_eq!(
        runner.layers[0].engine.serialized_state().unwrap()["steps"],
        json!([
            [{ "tile": lowest, "kind": "press" }],
            [{ "tile": lowest, "kind": "release" }],
        ]),
        "right after Play the press lands on step 1 and its release on step 2"
    );
    let replayed = (0..16)
        .flat_map(|_| {
            let messages = runner
                .send(HostMessage::TransportPulseStep {
                    pulses: 12,
                    source: SyncSource::Internal,
                    at_ppqn_pulse: None,
                    request_snapshot: Some(false),
                })
                .unwrap();
            audio(&messages)
        })
        .collect::<Vec<_>>();
    assert!(
        replayed.iter().any(
            |event| matches!(event, MusicalEvent::NoteOn { note: played, .. } if *played == note)
        ),
        "the loop plays the recorded tile on a later pass: {replayed:?}"
    );
}

#[test]
fn a_looper_that_is_not_recording_or_plays_another_slot_records_nothing() {
    let note = tile_notes()[0];

    let mut runner = playing_looper();
    press_key(&mut runner, "layers.0.build.behaviorConfig.toggleMode");
    assert_eq!(looper_mode_and_step(&runner).0, "play");
    send_note(&mut runner, [0x90, note, 100]);
    send_note(&mut runner, [0x80, note, 0]);
    assert!(recorded_events(&runner, 0).is_empty(), "punched out");

    let mut runner = playing_looper();
    let messages = send_note(&mut runner, [0x91, note, 100]);
    assert_eq!(audio(&messages).len(), 1, "I2 still sounds");
    assert!(recorded_events(&runner, 0).is_empty(), "the layer plays I1");
}

/// A Looper that is not the selected layer records a keyboard note under its Link as it is now,
/// as the selected one does: a row moved to another slot since its last step takes that slot's
/// notes.
#[test]
fn a_looper_that_is_not_selected_records_under_its_current_link() {
    let note = tile_notes()[0];
    let mut runner = playing_looper();
    runner.select_active_layer(1).unwrap();
    runner.layers[0].link.activate_slot = 1;
    runner.layers[0].link.stable_slot = 1;
    runner.layers[0].link.deactivate_slot = 1;

    send_note(&mut runner, [0x91, note, 100]);

    assert!(
        !recorded_events(&runner, 0).is_empty(),
        "the Looper now plays I2"
    );
}

#[test]
fn a_note_no_tile_plays_still_sounds_but_is_not_recorded() {
    let notes = tile_notes();
    let unmapped = (0..=127).find(|note| !notes.contains(note)).unwrap();
    let mut runner = playing_looper();

    let messages = send_note(&mut runner, [0x90, unmapped, 100]);

    assert_eq!(audio(&messages), vec![note_on(0, unmapped, 100, None)]);
    assert!(recorded_events(&runner, 0).is_empty());
}

#[test]
fn a_drum_slot_records_its_lowest_tile_stamped_with_the_voice() {
    let mut runner = playing_looper();
    runner.instruments[0].kind = InstrumentType::Drum;
    runner.instruments[0].drum_config["assignments"] = json!([
        { "x": 4, "y": 2, "voice": 1 },
        { "x": 6, "y": 0, "voice": 1 },
        { "x": 0, "y": 0, "voice": 0 },
    ]);
    let gm_note = drum_config::drum_voice_midi_note(&runner.instruments[0].drum_config, 1);

    send_note(&mut runner, [0x90, gm_note, 100]);

    assert_eq!(
        runner.layers[0].engine.serialized_state().unwrap()["steps"],
        json!([
            [{ "tile": 6, "kind": "press" }],
            [{ "tile": 6, "kind": "release" }],
        ]),
        "a drum hit records its press and release at once"
    );
}
