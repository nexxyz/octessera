use super::device_config_apply::{board_runner, reload_system_payload, save_setting_payload};
use super::midi_note_in::{audio, keyboard_runner, midi, note_off, send_note, MIDI_OUT_CHANNEL};
use super::*;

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

#[test]
fn notes_thru_is_off_by_default_and_a_key_on_a_midi_slot_plays_without_it() {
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
        assert_eq!(midi(&messages).len(), 1, "{behavior}: {messages:?}");
        let messages = send_note(&mut runner, [0x82, 62, 0]);
        assert_eq!(midi(&messages), [note_off(MIDI_OUT_CHANNEL, 62)]);

        let messages = send_note(&mut runner, [0x90, 60, 100]);
        assert!(
            !audio(&messages).is_empty(),
            "{behavior}: an internal slot still plays"
        );
    }
}
