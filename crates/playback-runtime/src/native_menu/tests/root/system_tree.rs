use super::section_1::{group_labels, system_labels};
use super::*;

#[test]
fn desktop_system_tree_has_exact_order() {
    let desktop = config();
    assert_eq!(
        system_labels(&desktop),
        vec![
            "Load Preset",
            "Saves",
            "Recording",
            "Notes",
            "Audio",
            "MIDI",
            "Display",
            "Maintenance",
            "Panic",
            "Basic Help",
            "Reboot",
            "Shutdown",
        ]
    );
    assert_eq!(
        group_labels(&desktop, "Recording"),
        vec!["Max Time", "Start Audio", "Audio+Video", "Stop"]
    );
    assert_eq!(group_labels(&desktop, "Load Preset"), vec!["(none)"]);
    assert_eq!(
        group_labels(&desktop, "Notes"),
        vec!["Vel Scale", "Vel Curve"]
    );
    assert_eq!(
        group_labels(&desktop, "MIDI"),
        vec![
            "MIDI Active",
            "Send MIDI",
            "Notes In",
            "Notes Thru",
            "Notes Transpose",
            "MIDI Host",
            "Sync / Clock"
        ]
    );
    assert_eq!(
        group_labels(&desktop, "MIDI > MIDI Host"),
        vec!["MIDI Out", "MIDI In"]
    );
    assert_eq!(
        group_labels(&desktop, "Audio"),
        vec!["Master Vol", "Polyphony", "Engine"]
    );
    assert_eq!(
        group_labels(&desktop, "Audio > Engine"),
        vec!["CPU Warn", "Bus Idle"]
    );
    assert_eq!(
        group_labels(&desktop, "Maintenance"),
        vec!["Updates", "Hardware Test", "Reset", "Sys. Info"]
    );
    assert_eq!(
        group_labels(&desktop, "Maintenance > Updates"),
        vec!["Check"]
    );
    assert_eq!(
        group_labels(&desktop, "Maintenance > Reset"),
        vec!["Empty Patch", "Factory Patch", "Factory System"]
    );
    assert_eq!(
        group_labels(&desktop, "Display"),
        vec![
            "Ghost Tiles",
            "Auto Map",
            "Aux Prio.",
            "Auto Hints",
            "Manual Hints",
            "Num Style",
            "Main Font",
            "Small Font",
            "Home Visual",
            "View on Back",
            "View at Boot",
            "Dim Timer",
            "OLED Sleep",
            "OLED Bright",
            "Grid Bright",
            "Button Bright"
        ]
    );
    assert_eq!(
        group_labels(&desktop, "Saves > Library"),
        vec![
            "Save As",
            "Load",
            "Rename",
            "Delete",
            "Save Current",
            "Refresh List"
        ]
    );
    assert_eq!(
        group_labels(&desktop, "Saves > Default"),
        vec!["Auto Save", "Backups", "Save Patch", "Load Patch"]
    );
    assert!(NativeMenuModel::new(desktop)
        .item_for_key("usb.midiOutEnabled")
        .is_none());
}

#[test]
fn orange_system_tree_has_exact_order() {
    let mut orange = config();
    orange.board = true;
    orange.audio_optimization_capacity_available = true;
    assert_eq!(
        system_labels(&orange),
        vec![
            "Load Preset",
            "Saves",
            "Recording",
            "Notes",
            "Audio",
            "MIDI",
            "Connections",
            "Display",
            "Live Show Mode",
            "Maintenance",
            "Panic",
            "Basic Help",
            "Reboot",
            "Shutdown",
        ]
    );
    assert_eq!(
        group_labels(&orange, "Audio"),
        vec![
            "USB Audio",
            "HDMI Audio",
            "Master Vol",
            "Perf. Mode",
            "Polyphony",
            "Engine",
        ]
    );
    assert_eq!(
        group_labels(&orange, "MIDI"),
        vec![
            "MIDI Active",
            "Send MIDI",
            "Notes In",
            "Notes Thru",
            "Notes Transpose",
            "MIDI Host",
            "USB Device",
            "Sync / Clock"
        ]
    );
    assert_eq!(
        group_labels(&orange, "MIDI > MIDI Host"),
        vec!["MIDI Out", "MIDI In"]
    );
    assert_eq!(group_labels(&orange, "MIDI > USB Device"), vec!["USB MIDI"]);
    assert_eq!(
        group_labels(&orange, "Connections > SD Card 2"),
        vec!["Start Transfer", "Stop Transfer"]
    );
    assert_eq!(
        group_labels(&orange, "Display > HDMI Video"),
        vec!["Mode", "Grid Lines"]
    );
    assert_eq!(
        group_labels(&orange, "Connections"),
        vec!["Wi-Fi", "Bluetooth", "SD Card 2"]
    );
    assert_eq!(
        group_labels(&orange, "Connections > Wi-Fi"),
        vec!["Wi-Fi", "Setup Portal"]
    );
    assert_eq!(
        group_labels(&orange, "Live Show Mode"),
        vec!["Start 48h", "End"]
    );
    assert_eq!(
        group_labels(&orange, "Maintenance"),
        vec![
            "Updates",
            "Backup / Restore",
            "Hardware Test",
            "Reset",
            "Sys. Info"
        ]
    );
    assert_eq!(
        group_labels(&orange, "Display").last().map(String::as_str),
        Some("HDMI Video")
    );
}

#[test]
fn raspberry_gadget_system_tree_has_exact_order() {
    let mut raspberry_gadget = config();
    raspberry_gadget.board = true;
    raspberry_gadget.audio_optimization_capacity_available = true;
    raspberry_gadget.usb_data_role_available = true;
    raspberry_gadget.usb_data_role = crate::native_runner::UsbDataRole::Gadget;
    assert_eq!(
        system_labels(&raspberry_gadget),
        vec![
            "Load Preset",
            "Saves",
            "Recording",
            "Notes",
            "Audio",
            "MIDI",
            "Connections",
            "Display",
            "Live Show Mode",
            "Maintenance",
            "Panic",
            "Basic Help",
            "Reboot",
            "Shutdown",
        ]
    );
    assert_eq!(
        group_labels(&raspberry_gadget, "MIDI"),
        vec![
            "MIDI Active",
            "Send MIDI",
            "Notes In",
            "Notes Thru",
            "Notes Transpose",
            "USB Device",
            "Sync / Clock"
        ]
    );
    assert_eq!(
        group_labels(&raspberry_gadget, "Audio"),
        vec![
            "USB Audio",
            "HDMI Audio",
            "Master Vol",
            "Perf. Mode",
            "Polyphony",
            "Engine",
        ]
    );
    assert_eq!(
        group_labels(&raspberry_gadget, "Connections"),
        vec!["Wi-Fi", "Bluetooth", "SD Card 2", "USB Role"]
    );
    assert_eq!(
        group_labels(&raspberry_gadget, "Maintenance"),
        vec![
            "Updates",
            "Backup / Restore",
            "Hardware Test",
            "Reset",
            "Sys. Info"
        ]
    );
    assert!(NativeMenuModel::new(raspberry_gadget.clone())
        .item_for_key("midi.output.none")
        .is_none());
    assert_eq!(
        group_labels(&raspberry_gadget, "Connections > SD Card 2"),
        vec!["Start Transfer", "Stop Transfer"]
    );
}

#[test]
fn raspberry_host_system_tree_has_exact_order() {
    let mut raspberry_host = config();
    raspberry_host.board = true;
    raspberry_host.audio_optimization_capacity_available = true;
    raspberry_host.usb_data_role_available = true;
    raspberry_host.usb_data_role = crate::native_runner::UsbDataRole::Host;
    assert_eq!(
        system_labels(&raspberry_host),
        vec![
            "Load Preset",
            "Saves",
            "Recording",
            "Notes",
            "Audio",
            "MIDI",
            "Connections",
            "Display",
            "Live Show Mode",
            "Maintenance",
            "Panic",
            "Basic Help",
            "Reboot",
            "Shutdown",
        ]
    );
    assert_eq!(
        group_labels(&raspberry_host, "MIDI"),
        vec![
            "MIDI Active",
            "Send MIDI",
            "Notes In",
            "Notes Thru",
            "Notes Transpose",
            "MIDI Host",
            "Sync / Clock"
        ]
    );
    assert_eq!(
        group_labels(&raspberry_host, "MIDI > MIDI Host"),
        vec!["MIDI Out", "MIDI In"]
    );
    assert_eq!(
        group_labels(&raspberry_host, "Audio"),
        vec![
            "HDMI Audio",
            "Master Vol",
            "Perf. Mode",
            "Polyphony",
            "Engine"
        ]
    );
    assert_eq!(
        group_labels(&raspberry_host, "Connections > SD Card 2"),
        vec!["Stop Transfer"]
    );
    assert!(NativeMenuModel::new(raspberry_host.clone())
        .item_for_key("usb.midiOutEnabled")
        .is_none());
    let role = NativeMenuModel::new(raspberry_host)
        .item_for_key("usb.dataRole")
        .expect("USB Role row");
    assert_eq!(
        role.value,
        NativeMenuValue::Enum {
            options: vec!["Gadget".into(), "Host".into()],
            selected: 1,
        }
    );
}

#[test]
pub(crate) fn every_control_key_names_the_section_that_owns_it() {
    use crate::native_menu::section_labels::key_home_section;
    fn walk(item: &NativeMenuItem, section: &str, wrong: &mut Vec<String>) {
        if let Some(key) = item.key.as_deref() {
            let picker = key.contains(':') || key.starts_with("binding.") || key.contains(".click");
            if !picker && key_home_section(key) != section {
                wrong.push(format!("{section}: {key}"));
            }
        }
        for child in &item.children {
            walk(child, section, wrong);
        }
    }
    let mut wrong = Vec::new();
    for config in representative_help_configs() {
        let menu = NativeMenuModel::new(config);
        for section in &menu.root.children {
            walk(section, &section.label, &mut wrong);
        }
    }
    wrong.dedup();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
