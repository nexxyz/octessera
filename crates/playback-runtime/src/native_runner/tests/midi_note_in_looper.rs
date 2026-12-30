//! Keyboard notes on its layer's channel an overdubbing Looper records as the tiles that play
//! them.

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
            [{ "tile": lowest, "kind": "press", "intensity": 100 }],
            [{ "tile": lowest, "kind": "release" }],
        ]),
        "right after Play the press lands on step 1 and its release on step 2"
    );
    let replayed = (0..16)
        .flat_map(|_| {
            let messages = internal_pulses(&mut runner, 12);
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
    press_key(&mut runner, "layers.0.build.looper.toggleMode");
    assert_eq!(looper_mode_and_step(&runner).0, "play");
    send_note(&mut runner, [0x90, note, 100]);
    send_note(&mut runner, [0x80, note, 0]);
    assert!(recorded_events(&runner, 0).is_empty(), "punched out");

    let mut runner = playing_looper();
    let messages = send_note(&mut runner, [0x91, note, 100]);
    assert_eq!(audio(&messages).len(), 1, "I2 still sounds");
    assert!(recorded_events(&runner, 0).is_empty(), "the layer plays I1");
}

/// A Looper that is not the selected layer records its own channel's keys as the selected one
/// does, whatever slots its rows play.
#[test]
fn a_looper_that_is_not_selected_records_its_channels_keys() {
    let note = tile_notes()[0];
    let mut runner = playing_looper();
    runner.select_active_layer(1).unwrap();
    runner.layers[0].link.activate.slot = 1;
    runner.layers[0].link.stable.slot = 1;
    runner.layers[0].link.deactivate.slot = 1;
    runner.refresh_all_layer_links();

    send_note(&mut runner, [0x90, note, 100]);

    assert!(
        !recorded_events(&runner, 0).is_empty(),
        "channel 1 is layer 1's"
    );
}

/// A key between two tiles' notes sounds as the nearest one's and records on it.
#[test]
fn a_note_no_tile_plays_sounds_and_records_as_the_nearest() {
    let mut runner = playing_looper();
    let link = &mut runner.layers[0].link;
    (link.scale, link.root) = ("major".into(), "C".into());
    runner.refresh_all_layer_links();
    let messages = send_note(&mut runner, [0x90, 61, 100]);
    assert_eq!(audio(&messages), vec![note_on(0, 60, 100, None)]);
    let tile = runner.layers[0].engine.tile_for_note(60).unwrap();
    assert_eq!(recorded_events(&runner, 0)[0]["tile"], json!(tile));
}

#[test]
fn a_note_beyond_the_layers_range_is_silent_and_not_recorded() {
    let mut runner = playing_looper();
    (
        runner.layers[0].link.lowest_note,
        runner.layers[0].link.highest_note,
    ) = (48, 72);
    runner.refresh_all_layer_links();
    for note in [47, 73] {
        assert!(
            audio(&send_note(&mut runner, [0x90, note, 100])).is_empty(),
            "{note}"
        );
        assert!(recorded_events(&runner, 0).is_empty(), "{note}");
    }
    for note in [48, 72] {
        assert_eq!(
            audio(&send_note(&mut runner, [0x90, note, 100])).len(),
            1,
            "{note}"
        );
    }
}

#[test]
fn a_drum_slot_records_its_lowest_tile_stamped_with_the_voice() {
    let mut runner = playing_looper();
    runner.instruments[0].kind = InstrumentType::Drum;
    assign_drum_pads(
        &mut runner.instruments[0],
        json!([
            { "x": 4, "y": 2, "voice": 1 },
            { "x": 6, "y": 0, "voice": 1 },
            { "x": 0, "y": 0, "voice": 0 },
        ]),
    );
    let gm_note = drum_config::drum_voice_midi_note(&runner.instruments[0].drum_config, 1);

    send_note(&mut runner, [0x90, gm_note, 100]);

    assert_eq!(
        runner.layers[0].engine.serialized_state().unwrap()["steps"],
        json!([
            [{ "tile": 6, "kind": "press", "intensity": 100 }],
            [],
        ]),
        "its release waits for the key-up"
    );
}

/// A key down while its layer's Tile On instrument changes keeps its tile down, as a finger does:
/// the Looper records one release, at its key-up.
#[test]
fn a_key_held_across_a_tile_on_inst_change_records_its_release_once() {
    let note = tile_notes()[0];
    let mut runner = playing_looper();

    send_note(&mut runner, [0x90, note, 100]);
    runner
        .edit_menu_key("layers.0.link.mapping.activate.slot", 1)
        .unwrap();
    assert_eq!(runner.layers[0].link.activate.slot, 1);
    send_note(&mut runner, [0x80, note, 0]);

    let kinds = recorded_events(&runner, 0)
        .iter()
        .map(|event| event["kind"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(kinds, ["press", "release"]);
}
