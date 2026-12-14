use super::*;
use crate::{
    RuntimeBluetoothDevice, RuntimeBluetoothDeviceAction, RuntimeBluetoothDeviceKind,
    RuntimeBluetoothPairing, RuntimeBluetoothStatus,
};

fn board_runner() -> NativeRunner {
    NativeRunner::new(NativeRunnerConfig {
        jack_audio_required: true,
        ..NativeRunnerConfig::default()
    })
    .unwrap()
}

fn press(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": "encoder_press", "id": "main" }))
}

fn back(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": "button_a", "pressed": true }))
}

fn device(address: &str, name: &str, paired: bool, connected: bool) -> RuntimeBluetoothDevice {
    RuntimeBluetoothDevice {
        address: address.into(),
        name: name.into(),
        kind: RuntimeBluetoothDeviceKind::Keyboard,
        paired,
        connected,
    }
}

fn send_status(runner: &mut NativeRunner, status: RuntimeBluetoothStatus) {
    runner
        .send(HostMessage::RuntimeResult {
            result: RuntimeStoreResult::BluetoothStatus { status },
        })
        .unwrap();
}

fn turn_bluetooth_on(runner: &mut NativeRunner) {
    assert!(runner.menu.focus_item_key("bluetooth.enabled"));
    press(runner);
    device_input(
        runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );
    press(runner);
}

#[test]
fn bluetooth_setting_reveals_device_pages_and_is_saved_with_the_system() {
    let mut runner = board_runner();
    assert!(!runner.menu.focus_item_key("bluetooth.pair:AA"));
    turn_bluetooth_on(&mut runner);

    assert!(runner.bluetooth.enabled);
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["bluetooth"],
        json!({ "enabled": true, "audio": false })
    );
    let system =
        super::super::system_persistence::SystemPersistenceState::system_document(&runner).unwrap();
    assert_eq!(
        system["runtimeConfig"]["bluetooth"],
        json!({ "enabled": true, "audio": false })
    );
}

#[test]
fn desktop_has_no_bluetooth_page() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(!runner.menu.focus_item_key("bluetooth.enabled"));
}

#[test]
fn pair_new_opens_and_scans_before_anything_is_found() {
    let mut runner = board_runner();
    turn_bluetooth_on(&mut runner);
    assert!(runner.menu.focus_item_key("bluetooth.pair"));

    let entered = press(&mut runner);
    assert_eq!(
        effects(&entered),
        vec![RuntimePlatformEffect::BluetoothScan { active: true }]
    );
    assert!(runner.in_bluetooth_pair_page());
    assert_eq!(
        effects(&back(&mut runner)),
        vec![RuntimePlatformEffect::BluetoothScan { active: false }]
    );
}

#[test]
fn pair_new_scans_while_open_and_pairs_a_found_keyboard() {
    let mut runner = board_runner();
    turn_bluetooth_on(&mut runner);
    send_status(
        &mut runner,
        RuntimeBluetoothStatus {
            powered: true,
            devices: vec![
                device("AA", "Keys", false, false),
                RuntimeBluetoothDevice {
                    kind: RuntimeBluetoothDeviceKind::Audio,
                    ..device("CC", "Speaker", false, false)
                },
            ],
            ..RuntimeBluetoothStatus::default()
        },
    );

    assert!(runner.menu.focus_item_key("bluetooth.pair:AA"));
    runner.menu.back();
    let entered = press(&mut runner);
    assert_eq!(
        effects(&entered),
        vec![RuntimePlatformEffect::BluetoothScan { active: true }]
    );

    let paired = press(&mut runner);
    assert_eq!(
        effects(&paired),
        vec![RuntimePlatformEffect::BluetoothDevice {
            address: "AA".into(),
            action: RuntimeBluetoothDeviceAction::Pair,
        }]
    );

    let left = back(&mut runner);
    assert_eq!(
        effects(&left),
        vec![RuntimePlatformEffect::BluetoothScan { active: false }]
    );
}

#[test]
fn paired_device_rows_toggle_the_connection_and_forget() {
    let mut runner = board_runner();
    turn_bluetooth_on(&mut runner);
    send_status(
        &mut runner,
        RuntimeBluetoothStatus {
            powered: true,
            devices: vec![device("AA", "Keys", true, true)],
            ..RuntimeBluetoothStatus::default()
        },
    );

    assert!(runner.menu.focus_item_key("bluetooth.toggle:AA"));
    assert_eq!(
        effects(&press(&mut runner)),
        vec![RuntimePlatformEffect::BluetoothDevice {
            address: "AA".into(),
            action: RuntimeBluetoothDeviceAction::Disconnect,
        }]
    );
    assert!(runner.menu.focus_item_key("bluetooth.forget:AA"));
    assert_eq!(
        effects(&press(&mut runner)),
        vec![RuntimePlatformEffect::BluetoothDevice {
            address: "AA".into(),
            action: RuntimeBluetoothDeviceAction::Forget,
        }]
    );
}

#[test]
fn pairing_code_takes_over_the_display_until_cancelled() {
    let mut runner = board_runner();
    turn_bluetooth_on(&mut runner);
    send_status(
        &mut runner,
        RuntimeBluetoothStatus {
            powered: true,
            pairing: Some(RuntimeBluetoothPairing {
                address: "AA".into(),
                name: "Keys".into(),
                code: Some("123456".into()),
            }),
            ..RuntimeBluetoothStatus::default()
        },
    );
    let display = &runner.snapshot().unwrap()["display"];
    assert_eq!(display["title"], "Bluetooth");
    assert!(display["lines"]
        .as_array()
        .unwrap()
        .iter()
        .any(|line| line == "123456 + Enter"));

    assert_eq!(
        effects(&back(&mut runner)),
        vec![RuntimePlatformEffect::BluetoothDevice {
            address: "AA".into(),
            action: RuntimeBluetoothDeviceAction::CancelPairing,
        }]
    );
    assert_ne!(runner.snapshot().unwrap()["display"]["title"], "Bluetooth");
}

#[test]
fn status_message_is_shown_once_as_a_toast() {
    let mut runner = board_runner();
    runner.display.oled_splash_until = None;
    send_status(
        &mut runner,
        RuntimeBluetoothStatus {
            message: Some("Paired Keys".into()),
            ..RuntimeBluetoothStatus::default()
        },
    );
    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some("Paired Keys")
    );
    assert_eq!(
        runner.bluetooth.status.as_ref().unwrap().message,
        None,
        "the message is consumed so a later rebuild does not repeat it"
    );
}

fn speaker(address: &str, paired: bool, connected: bool) -> RuntimeBluetoothDevice {
    RuntimeBluetoothDevice {
        kind: RuntimeBluetoothDeviceKind::Audio,
        ..device(address, "Speaker", paired, connected)
    }
}

fn turn_audio_out_on(runner: &mut NativeRunner) {
    assert!(runner.menu.focus_item_key("bluetooth.audio"));
    press(runner);
    device_input(
        runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );
    press(runner);
}

#[test]
fn audio_out_picks_the_connected_paired_speaker() {
    let mut runner = board_runner();
    turn_bluetooth_on(&mut runner);
    send_status(
        &mut runner,
        RuntimeBluetoothStatus {
            powered: true,
            devices: vec![device("KB", "Keys", true, true), speaker("SP", true, true)],
            ..RuntimeBluetoothStatus::default()
        },
    );
    assert_eq!(runner.bluetooth_audio_sink(), None);

    turn_audio_out_on(&mut runner);
    assert!(runner.bluetooth.audio);
    assert_eq!(runner.bluetooth_audio_sink(), Some("SP"));
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["bluetooth"],
        json!({ "enabled": true, "audio": true })
    );

    send_status(
        &mut runner,
        RuntimeBluetoothStatus {
            powered: true,
            devices: vec![speaker("SP", true, false)],
            ..RuntimeBluetoothStatus::default()
        },
    );
    assert_eq!(runner.bluetooth_audio_sink(), None);
}

#[test]
fn pair_new_lists_speakers_as_well_as_keyboards() {
    let mut runner = board_runner();
    turn_bluetooth_on(&mut runner);
    send_status(
        &mut runner,
        RuntimeBluetoothStatus {
            powered: true,
            scanning: true,
            devices: vec![
                device("KB", "Keys", false, false),
                speaker("SP", false, false),
            ],
            ..RuntimeBluetoothStatus::default()
        },
    );
    assert!(runner.menu.focus_item_key("bluetooth.pair:KB"));
    assert!(runner.menu.focus_item_key("bluetooth.pair:SP"));
}

#[test]
fn bluetooth_changes_update_their_rows_in_place_to_match_a_full_rebuild() {
    let mut runner = board_runner();
    let rebuilds = runner.menu.rebuild_count;
    turn_bluetooth_on(&mut runner);
    send_status(
        &mut runner,
        RuntimeBluetoothStatus {
            powered: true,
            devices: vec![
                device("AA", "Keys", true, true),
                device("BB", "Pad", false, false),
            ],
            ..RuntimeBluetoothStatus::default()
        },
    );

    assert_eq!(runner.menu.rebuild_count, rebuilds);
    assert_eq!(
        runner.menu.root,
        crate::native_menu::NativeMenuModel::new(runner.menu_config()).root
    );
    assert!(runner.menu.focus_item_key("bluetooth.pair:BB"));
}

fn pair_page_rows(runner: &NativeRunner) -> Vec<(String, u16)> {
    let snapshot = runner.menu.snapshot();
    snapshot
        .lines
        .iter()
        .map(|line| line.trim().to_string())
        .zip(snapshot.colors.iter().copied())
        .collect()
}

fn turn(runner: &mut NativeRunner, delta: i32) {
    device_input(
        runner,
        json!({ "type": "encoder_turn", "delta": delta, "id": "main" }),
    );
}

#[test]
fn pair_new_shows_searching_until_the_scan_ends_then_offers_search_again() {
    let mut runner = board_runner();
    turn_bluetooth_on(&mut runner);
    assert!(runner.menu.focus_item_key("bluetooth.pair"));
    let _ = press(&mut runner);
    let rows = pair_page_rows(&runner);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "Searching...");
    let section = runner.menu.snapshot().section_color;
    assert_eq!(rows[0].1, (section >> 1) & 0x7BEF, "the row is dim");

    let scanning = RuntimeBluetoothStatus {
        powered: true,
        scanning: true,
        devices: vec![device("KB", "Keys", false, false)],
        ..RuntimeBluetoothStatus::default()
    };
    send_status(&mut runner, scanning.clone());
    let rows = pair_page_rows(&runner);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[1].0, "Searching...");
    turn(&mut runner, 1);
    assert!(
        effects(&press(&mut runner)).is_empty(),
        "Searching... is inert"
    );
    assert!(runner.in_bluetooth_pair_page());

    send_status(
        &mut runner,
        RuntimeBluetoothStatus {
            scanning: false,
            devices: vec![],
            ..scanning
        },
    );
    let rows = pair_page_rows(&runner);
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(rows[0].0.contains("Keys"), "found devices stay: {rows:?}");
    assert!(rows[1].0.contains("Search Again"), "{rows:?}");
    assert_eq!(rows[1].1, section);
    turn(&mut runner, 1);
    assert_eq!(
        effects(&press(&mut runner)),
        vec![RuntimePlatformEffect::BluetoothScan { active: true }]
    );
    assert_eq!(pair_page_rows(&runner).last().unwrap().0, "Searching...");
    assert_eq!(
        effects(&back(&mut runner)),
        vec![RuntimePlatformEffect::BluetoothScan { active: false }]
    );
}

#[test]
fn a_refused_search_ends_searching_and_offers_search_again() {
    let mut runner = board_runner();
    turn_bluetooth_on(&mut runner);
    assert!(runner.menu.focus_item_key("bluetooth.pair"));
    let _ = press(&mut runner);
    assert_eq!(pair_page_rows(&runner)[0].0, "Searching...");

    send_status(
        &mut runner,
        RuntimeBluetoothStatus {
            message: Some("Search failed".into()),
            ..RuntimeBluetoothStatus::default()
        },
    );

    let rows = pair_page_rows(&runner);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows[0].0.contains("Search Again"), "{rows:?}");
    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some("Search failed")
    );
}

#[test]
fn a_status_result_keeps_the_pair_new_cursor_on_its_device() {
    let mut runner = board_runner();
    turn_bluetooth_on(&mut runner);
    let found = |devices: Vec<RuntimeBluetoothDevice>| RuntimeBluetoothStatus {
        powered: true,
        scanning: true,
        devices,
        ..RuntimeBluetoothStatus::default()
    };
    let bravo = || device("BB", "Bravo", false, false);
    let charlie = || device("CC", "Charlie", false, false);
    send_status(&mut runner, found(vec![bravo(), charlie()]));
    assert!(runner.menu.focus_item_key("bluetooth.pair"));
    press(&mut runner);
    assert!(runner.menu.focus_item_key("bluetooth.pair:CC"));

    send_status(
        &mut runner,
        found(vec![
            device("AA", "Alpha", false, false),
            bravo(),
            charlie(),
        ]),
    );
    assert_eq!(runner.menu.current_key(), Some("bluetooth.pair:CC"));
    send_status(&mut runner, found(vec![bravo()]));
    assert!(runner.in_bluetooth_pair_page());
    assert_eq!(runner.menu.current_label(), Some("Searching..."));
    assert!(!runner.menu.state.editing);
}

#[test]
fn a_failed_pairing_keeps_the_found_devices_listed() {
    let mut runner = board_runner();
    turn_bluetooth_on(&mut runner);
    send_status(
        &mut runner,
        RuntimeBluetoothStatus {
            powered: true,
            devices: vec![
                device("AA", "Keys", false, false),
                device("BB", "Pad", false, false),
            ],
            ..RuntimeBluetoothStatus::default()
        },
    );
    assert!(runner.menu.focus_item_key("bluetooth.pair:AA"));

    send_status(
        &mut runner,
        RuntimeBluetoothStatus {
            powered: true,
            devices: vec![],
            message: Some("Pairing failed".into()),
            ..RuntimeBluetoothStatus::default()
        },
    );

    assert!(runner.menu.focus_item_key("bluetooth.pair:AA"));
    assert!(runner.menu.focus_item_key("bluetooth.pair:BB"));
}
