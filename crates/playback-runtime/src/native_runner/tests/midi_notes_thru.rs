use super::device_config_apply::{board_runner, reload_system_payload, save_setting_payload};
use super::midi_note_in::{
    audio, keyboard_runner, midi, note_off, playing_looper, recorded_events, send_note, tile_notes,
    MIDI_OUT_CHANNEL,
};
use super::*;
use crate::native_runner::midi_drum::NativeMidiDrumTile;

const NOTES_THRU: &str = "midi.notesThru";

#[test]
fn notes_thru_turned_on_survives_a_system_save_and_reload() {
    let mut runner = board_runner(false);
    assert!(!runner.midi.notes_thru);

    let saved = save_setting_payload(&mut runner, NOTES_THRU, 1, "notes-thru-save");
    assert!(runner.midi.notes_thru);
    assert_eq!(saved["runtimeConfig"]["midi"]["notesThru"], true);

    let reloaded = reload_system_payload(saved);
    assert!(reloaded.midi.notes_thru);
    assert_eq!(
        reloaded.menu.value_for_key(NOTES_THRU).as_deref(),
        Some("true")
    );
}

/// The Looper's Link plays slot 1; with Notes Thru off a key on it, as a MIDI Inst. or a MIDI
/// Drum stamped with that note, is neither forwarded nor recorded. With it on, the same key is both.
#[test]
fn with_notes_thru_off_a_looper_records_no_key_on_a_midi_slot() {
    let note = tile_notes()[0];
    for drum in [false, true] {
        for thru in [true, false] {
            let mut runner = playing_looper();
            runner.midi.notes_thru = thru;
            let instrument = &mut runner.instruments[0];
            if drum {
                instrument.kind = InstrumentType::MidiDrum;
                instrument.midi_drum.settings.enabled = true;
                instrument.midi_drum.assignments = vec![NativeMidiDrumTile {
                    x: 3,
                    y: 1,
                    note,
                    velocity: 100,
                }];
            } else {
                instrument.kind = InstrumentType::Midi;
                instrument.midi_enabled = true;
            }

            let messages = send_note(&mut runner, [0x90, note, 100]);
            send_note(&mut runner, [0x80, note, 0]);

            let what = format!("drum={drum} thru={thru}");
            assert_eq!(!midi(&messages).is_empty(), thru, "{what}: forwarded");
            assert_eq!(
                !recorded_events(&runner, 0).is_empty(),
                thru,
                "{what}: recorded"
            );
        }
    }
}

#[test]
fn notes_thru_is_off_by_default_and_a_key_on_a_midi_slot_then_sends_nothing() {
    let factory = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(!factory.midi.notes_thru);
    assert_eq!(
        factory.menu.value_for_key(NOTES_THRU).as_deref(),
        Some("false")
    );

    for behavior in ["keys", "looper"] {
        let mut runner = keyboard_runner(behavior);
        runner.midi.notes_thru = false;
        let messages = send_note(&mut runner, [0x92, 62, 100]);
        assert!(midi(&messages).is_empty(), "{behavior}: {messages:?}");
        assert!(runner.keyboard_notes.is_empty(), "{behavior}: no key held");
        let messages = send_note(&mut runner, [0x82, 62, 0]);
        assert!(midi(&messages).is_empty(), "{behavior}: {messages:?}");

        let messages = send_note(&mut runner, [0x90, 60, 100]);
        assert!(
            !audio(&messages).is_empty(),
            "{behavior}: an internal slot still plays"
        );
    }
}

#[test]
fn a_system_saved_before_notes_thru_loads_with_it_off() {
    let system: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/saved_stores/v0.8.14/system.json"
    ))
    .unwrap();
    assert!(system["runtimeConfig"]["midi"].get("notesThru").is_none());
    let factory = split_system_patch_documents(
        &serde_json::from_str(include_str!(
            "../../../../../config/generated/pi/default.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let full = compose_local_system_patch_documents(&system, &factory.patch).unwrap();
    assert_eq!(full["runtimeConfig"]["midi"]["notesThru"], json!(false));

    let mut runner = keyboard_runner("keys");
    assert!(runner.midi.notes_thru);
    runner.apply_config_payload(full).unwrap();
    assert!(!runner.midi.notes_thru);
}

#[test]
fn switching_notes_thru_off_ends_only_the_forwarded_keys() {
    let mut runner = keyboard_runner("keys");
    send_note(&mut runner, [0x90, 60, 100]);
    send_note(&mut runner, [0x92, 62, 90]);
    assert!(runner.menu.focus_item_key(NOTES_THRU));

    assert!(runner.menu.set_bool_value_for_key(NOTES_THRU, false));
    runner.apply_or_schedule_menu_key(NOTES_THRU).unwrap();
    assert!(!runner.midi.notes_thru);
    let messages = runner.messages_without_snapshot().unwrap();
    assert_eq!(midi(&messages), vec![note_off(MIDI_OUT_CHANNEL, 62)]);
    assert!(!audio(&messages).contains(&note_off(0, 60)), "{messages:?}");

    let messages = send_note(&mut runner, [0x82, 62, 0]);
    assert!(midi(&messages).is_empty(), "the key-up sends nothing more");
    let messages = send_note(&mut runner, [0x80, 60, 0]);
    assert!(audio(&messages).contains(&note_off(0, 60)), "{messages:?}");
}
