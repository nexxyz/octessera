use super::section_1::{group_labels, system_labels};
use super::*;

#[test]
fn desktop_system_tree_has_exact_order() {
    let desktop = config();
    assert_eq!(
        system_labels(&desktop),
        vec![
            "Presets",
            "Saves",
            "Recording",
            "Controls",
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
    assert_eq!(group_labels(&desktop, "Recording"), vec!["Max Time"]);
    assert_eq!(group_labels(&desktop, "Presets > Load"), vec!["(none)"]);
    assert_eq!(
        group_labels(&desktop, "Controls"),
        vec!["Auto Map", "Aux Prio.", "Auto Hints", "Manual Hints",]
    );
    assert_eq!(
        group_labels(&desktop, "MIDI"),
        vec![
            "MIDI Active",
            "Send MIDI",
            "Notes In",
            "Notes Thru",
            "In Transp.",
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
        vec!["Master Vol", "Audio Out", "CPU Guard", "Engine"]
    );
    assert_eq!(
        group_labels(&desktop, "Audio > Audio Out"),
        vec!["System Default"]
    );
    assert_eq!(
        group_labels(&desktop, "Audio > Engine"),
        vec!["CPU Warn", "Bus Idle"]
    );
    assert_eq!(
        group_labels(&desktop, "Maintenance"),
        vec![
            "Updates",
            "Saved Copies",
            "Hardware Test",
            "Reset",
            "Sys. Info"
        ]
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
        group_labels(&desktop, "Presets"),
        vec![
            "Load",
            "Save",
            "Save As",
            "Rename",
            "Delete",
            "Refresh List"
        ]
    );
    assert_eq!(
        group_labels(&desktop, "Saves"),
        vec![
            "Auto Save",
            "Backups",
            "Save Default",
            "Load Default",
            "Save System",
            "Load System"
        ]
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
            "Presets",
            "Saves",
            "Recording",
            "Controls",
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
            "Master Vol",
            "USB Audio",
            "HDMI Audio",
            "Perf. Mode",
            "CPU Guard",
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
            "In Transp.",
            "MIDI Host",
            "USB MIDI",
            "Sync / Clock"
        ]
    );
    assert_eq!(
        group_labels(&orange, "MIDI > MIDI Host"),
        vec!["MIDI Out", "MIDI In"]
    );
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
            "Saved Copies",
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
            "Presets",
            "Saves",
            "Recording",
            "Controls",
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
            "In Transp.",
            "USB MIDI",
            "Sync / Clock"
        ]
    );
    assert_eq!(
        group_labels(&raspberry_gadget, "Audio"),
        vec![
            "Master Vol",
            "USB Audio",
            "HDMI Audio",
            "Perf. Mode",
            "CPU Guard",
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
            "Saved Copies",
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
            "Presets",
            "Saves",
            "Recording",
            "Controls",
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
            "In Transp.",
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
            "Master Vol",
            "HDMI Audio",
            "Perf. Mode",
            "CPU Guard",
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
pub(crate) fn only_system_rows_are_system_settings_and_actions() {
    use crate::native_menu::section_labels::{
        is_system_action, is_system_setting_key, SYSTEM_LABEL,
    };
    fn walk(item: &NativeMenuItem, section: &str, wrong: &mut Vec<String>) {
        let system = section == SYSTEM_LABEL;
        match (&item.key, &item.value) {
            (_, NativeMenuValue::Action(NativeMenuAction::PlatformEffect(action)))
                if is_system_action(action) != system =>
            {
                wrong.push(format!("{section}: {action:?}"));
            }
            (
                Some(key),
                NativeMenuValue::Number { .. }
                | NativeMenuValue::Enum { .. }
                | NativeMenuValue::Bool { .. },
            ) if is_system_setting_key(key) != system => wrong.push(format!("{section}: {key}")),
            _ => {}
        }
        for child in &item.children {
            walk(child, section, wrong);
        }
    }
    let mut wrong = Vec::new();
    for menu in representative_help_menus() {
        for section in &menu.root.children {
            walk(section, &section.label, &mut wrong);
        }
    }
    wrong.dedup();
    assert!(wrong.is_empty(), "{wrong:#?}");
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
    for menu in representative_help_menus() {
        for section in &menu.root.children {
            walk(section, &section.label, &mut wrong);
        }
    }
    wrong.dedup();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
