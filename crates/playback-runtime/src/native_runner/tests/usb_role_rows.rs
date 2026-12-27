use super::audio_restart_persistence::{back, press, turn};
use super::device_config_apply::{board_runner, commit_setting};
use super::*;
use crate::native_menu::NativeMenuItem;

#[test]
fn usb_role_changes_its_rows_in_place_to_match_a_full_rebuild() {
    let mut runner = board_runner(true);
    runner.audio_io.audio_outputs = AudioOutputSet::from_flags(true, true, false).unwrap();
    runner.audio_io.midi_to_computer = true;
    runner.midi_outputs = vec![MidiPort {
        id: "name:Keys".into(),
        name: "Keys".into(),
    }];
    runner.rebuild_menu();
    let rebuilds = runner.menu.rebuild_count;

    for delta in [1, -1] {
        let _ = commit_setting(&mut runner, "usb.dataRole", delta);
        assert_eq!(runner.menu.rebuild_count, rebuilds);
        assert_eq!(
            runner.menu.root,
            crate::native_menu::NativeMenuModel::new(runner.menu_config()).root
        );
    }
    assert_eq!(runner.audio_io.usb_data_role, UsbDataRole::Gadget);
    assert!(runner.menu.focus_item_key("audioOutputs.usb"));
}

#[test]
fn reentering_audio_after_a_usb_role_flip_starts_at_its_first_row() {
    let mut runner = board_runner(true);
    runner.audio_io.audio_outputs = AudioOutputSet::from_flags(true, true, false).unwrap();
    runner.rebuild_menu();
    assert!(runner.menu.focus_item_key("audioOutputs.hdmi"));
    back(&mut runner);

    let _ = commit_setting(&mut runner, "usb.dataRole", 1);
    assert_eq!(runner.audio_io.usb_data_role, UsbDataRole::Host);
    while runner.menu.current_group_path() != "Menu > System" {
        back(&mut runner);
    }
    let selected = |runner: &NativeRunner| {
        let snapshot = runner.menu.snapshot();
        snapshot
            .selected_row
            .and_then(|row| snapshot.lines.get(row).cloned())
            .unwrap_or_default()
    };
    for _ in 0..16 {
        if selected(&runner).trim_start().starts_with("Audio") {
            break;
        }
        turn(&mut runner, -1);
    }
    press(&mut runner);

    assert_eq!(runner.menu.current_group_path(), "Menu > System > Audio");
    assert_eq!(runner.menu.state.cursor, 0);
}

fn midi_rows(runner: &NativeRunner) -> Vec<String> {
    fn midi(item: &NativeMenuItem) -> Option<&NativeMenuItem> {
        if item
            .children
            .iter()
            .any(|child| child.key.as_deref() == Some("midiEnabled"))
        {
            return Some(item);
        }
        item.children.iter().find_map(midi)
    }
    midi(&runner.menu.root)
        .expect("the MIDI page")
        .children
        .iter()
        .map(|item| item.label.clone())
        .collect()
}

#[test]
fn orange_midi_to_shows_midi_gear_at_once_and_keeps_the_picks() {
    let mut runner = board_runner(false);
    runner.midi_outputs = vec![MidiPort {
        id: "name:Synth".into(),
        name: "Synth".into(),
    }];
    runner.midi.output_id = Some("name:Synth".into());
    runner.rebuild_menu();
    let gear = |runner: &NativeRunner| midi_rows(runner).contains(&"MIDI Gear".to_owned());
    assert!(gear(&runner), "a board starts at MIDI Gear");
    assert!(runner.menu.focus_item_key("usb.midiOutEnabled"));
    press(&mut runner);

    for (delta, to_computer) in [(-1, true), (1, false)] {
        let cursor = runner.menu.state.cursor;
        turn(&mut runner, delta);
        assert_eq!(runner.audio_io.midi_to_computer, to_computer);
        assert_eq!(runner.menu.state.cursor, cursor);
        assert_eq!(runner.menu.current_label(), Some("MIDI To"));
        assert!(runner.menu.state.editing);
        assert_eq!(
            runner.menu.root,
            crate::native_menu::NativeMenuModel::new(runner.menu_config()).root
        );
        assert_eq!(runner.midi.output_id.as_deref(), Some("name:Synth"));
        assert_eq!(
            runner.menu.item_for_key("midi.output.none").is_some(),
            !to_computer
        );
    }
}

#[test]
fn raspberry_connects_midi_to_the_computer_or_off_and_to_gear_over_usb_to() {
    let mut runner = board_runner(true);
    let _ = commit_setting(&mut runner, "usb.midiOutEnabled", -1);
    assert!(runner.audio_io.midi_to_computer);
    assert_eq!(
        runner.menu.value_for_key("usb.midiOutEnabled").as_deref(),
        Some("Computer")
    );
    let _ = commit_setting(&mut runner, "usb.midiOutEnabled", 1);
    assert_eq!(
        runner.menu.value_for_key("usb.midiOutEnabled").as_deref(),
        Some("Off")
    );
    assert!(!midi_rows(&runner).contains(&"MIDI Gear".to_owned()));

    let _ = commit_setting(&mut runner, "usb.dataRole", 1);
    assert_eq!(
        runner.menu.value_for_key("usb.dataRole").as_deref(),
        Some("USB Gear")
    );
    let rows = midi_rows(&runner);
    assert!(rows.contains(&"MIDI Gear".to_owned()));
    assert!(!rows.contains(&"MIDI To".to_owned()));
}
