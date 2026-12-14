use super::midi_note_in::{
    audio, keyboard_runner, note_off, note_on, playing_looper, send_note, tile_notes,
};
use super::*;
use crate::MidiControlChange;

fn send_cc(runner: &mut NativeRunner, status: u8, controller: u8, value: u8) -> Vec<RunnerMessage> {
    let change = MidiControlChange::parse(&[status, controller, value]).unwrap();
    runner.send(change.into()).unwrap()
}

#[test]
fn a_key_up_under_the_pedal_waits_for_the_pedal_to_come_up() {
    let mut runner = keyboard_runner("keys");
    assert!(audio(&send_note(&mut runner, [0x90, 60, 100])).contains(&note_on(0, 60, 100, None)));
    send_cc(&mut runner, 0xB0, 64, 127);

    assert!(audio(&send_note(&mut runner, [0x80, 60, 0])).is_empty());
    assert_eq!(runner.keyboard_keys(), vec![(0, 60)], "the key stays down");

    assert_eq!(
        audio(&send_cc(&mut runner, 0xB0, 64, 0)),
        vec![note_off(0, 60)]
    );
    assert!(runner.keyboard_keys().is_empty());
    assert_eq!(audio(&send_note(&mut runner, [0x90, 62, 100])).len(), 1);
    assert_eq!(
        audio(&send_note(&mut runner, [0x80, 62, 0])),
        vec![note_off(0, 62)]
    );
}

#[test]
fn a_drum_slot_lets_its_key_go_at_once_under_the_pedal() {
    let mut runner = keyboard_runner("keys");
    runner.instruments[0].kind = InstrumentType::Drum;
    send_cc(&mut runner, 0xB0, 64, 127);
    send_note(&mut runner, [0x90, 60, 100]);
    send_note(&mut runner, [0x80, 60, 0]);
    assert!(
        runner.keyboard_keys().is_empty(),
        "no key waits on the pedal"
    );
}

#[test]
fn the_pedal_is_per_channel_and_a_key_pressed_again_strikes_afresh() {
    let mut runner = keyboard_runner("keys");
    send_cc(&mut runner, 0xB1, 64, 127);
    send_note(&mut runner, [0x90, 60, 100]);
    assert_eq!(
        audio(&send_note(&mut runner, [0x80, 60, 0])),
        vec![note_off(0, 60)]
    );

    send_cc(&mut runner, 0xB0, 64, 127);
    send_note(&mut runner, [0x90, 61, 100]);
    send_note(&mut runner, [0x80, 61, 0]);
    let again = audio(&send_note(&mut runner, [0x90, 61, 90]));
    assert_eq!(again, vec![note_off(0, 61), note_on(0, 61, 90, None)]);
}

#[test]
fn a_one_shot_that_cuts_on_note_off_is_cut_when_the_pedal_comes_up() {
    let mut runner = keyboard_runner("keys");
    runner.instruments[1].note_off_cuts = true;
    send_cc(&mut runner, 0xB1, 64, 127);
    let on = audio(&send_note(&mut runner, [0x91, 64, 100]));
    assert_eq!(on.len(), 1);
    assert!(audio(&send_note(&mut runner, [0x81, 64, 0])).is_empty());
    assert_eq!(
        audio(&send_cc(&mut runner, 0xB1, 64, 0)),
        vec![note_off(1, 64)]
    );
}

#[test]
fn all_notes_off_sound_off_and_reset_all_controllers_release_the_held_keys_and_the_pedal() {
    for controller in [120, 121, 123] {
        let mut runner = keyboard_runner("keys");
        send_cc(&mut runner, 0xB0, 64, 127);
        send_note(&mut runner, [0x90, 60, 100]);
        send_note(&mut runner, [0x80, 60, 0]);
        let messages = send_cc(&mut runner, 0xB0, controller, 0);
        assert!(
            audio(&messages).contains(&note_off(0, 60)),
            "{controller}: {messages:?}"
        );
        send_note(&mut runner, [0x90, 62, 100]);
        assert_eq!(
            audio(&send_note(&mut runner, [0x80, 62, 0])),
            vec![note_off(0, 62)],
            "{controller} cleared the pedal"
        );
    }
}

#[test]
fn notes_in_turning_off_releases_the_sustained_keys_and_clears_the_pedal() {
    let mut runner = keyboard_runner("keys");
    send_cc(&mut runner, 0xB0, 64, 127);
    send_note(&mut runner, [0x90, 60, 100]);
    send_note(&mut runner, [0x80, 60, 0]);
    assert!(runner.menu.set_bool_value_for_key("midi.notesIn", false));
    runner.apply_or_schedule_menu_key("midi.notesIn").unwrap();
    let released = runner.messages_without_snapshot().unwrap();
    assert!(audio(&released).contains(&note_off(0, 60)));
    assert!(runner.keyboard_keys().is_empty());
}

#[test]
fn an_overdubbing_looper_records_the_release_when_the_pedal_comes_up() {
    let note = tile_notes()[0];
    let mut runner = playing_looper();
    send_cc(&mut runner, 0xB0, 64, 127);
    send_note(&mut runner, [0x90, note, 100]);
    send_note(&mut runner, [0x80, note, 0]);
    let steps = |runner: &NativeRunner| {
        runner.layers[0].engine.serialized_state().unwrap()["steps"].to_string()
    };
    assert!(!steps(&runner).contains("release"), "{}", steps(&runner));
    send_cc(&mut runner, 0xB0, 64, 0);
    assert!(steps(&runner).contains("release"), "{}", steps(&runner));
}
