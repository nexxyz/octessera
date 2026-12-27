use super::*;

#[test]
pub(crate) fn orange_shows_midi_gear_only_while_connected_to_it() {
    let mut config = config();
    config.board = true;
    config.audio_optimization_capacity_available = true;
    config.usb_data_role = crate::native_runner::UsbDataRole::Host;

    assert!(!super::section_1::system_labels(&config)
        .iter()
        .any(|label| label == "USB To"));
    assert_eq!(
        super::section_1::group_labels(&config, "Audio"),
        vec![
            "Master Vol",
            "USB Audio",
            "HDMI Audio",
            "Perf. Mode",
            "CPU Guard",
            "Engine"
        ]
    );
    assert_eq!(
        super::section_1::group_labels(&config, "MIDI"),
        vec![
            "MIDI Active",
            "Send MIDI",
            "Notes In",
            "Notes Thru",
            "In Transp.",
            "MIDI To",
            "MIDI Gear",
            "Sync / Clock"
        ]
    );
    assert_eq!(
        super::section_1::group_labels(&config, "MIDI > MIDI Gear"),
        vec!["MIDI Out", "MIDI In"]
    );
    config.midi_to_computer = true;
    assert!(!super::section_1::group_labels(&config, "MIDI")
        .iter()
        .any(|label| label == "MIDI Gear"));
    assert_eq!(
        super::section_1::group_labels(&config, "Connections > SD Card 2"),
        vec!["Start Transfer", "Stop Transfer"]
    );
}
