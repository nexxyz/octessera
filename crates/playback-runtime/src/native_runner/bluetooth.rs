use super::snapshot::display::DisplaySnapshot;
use super::{DeviceInput, NativeRunner, OLED_BODY_ROWS};
use crate::native_menu::NativeBluetoothRows;
use crate::oled_frame::OledDisplayLayout;
use crate::protocol::{
    RunnerMessage, RuntimeBluetoothDevice, RuntimeBluetoothDeviceAction,
    RuntimeBluetoothDeviceKind, RuntimeBluetoothPairing, RuntimeBluetoothStatus,
    RuntimePlatformEffect, RuntimeStoreResult,
};

pub(super) const PAIR_NEW_LABEL: &str = "Pair New";
const PAIR_NEW_PATH: &str = "Bluetooth > Pair New";

#[derive(Clone, Debug, Default)]
pub(super) struct NativeBluetoothState {
    pub(super) enabled: bool,
    pub(super) audio: bool,
    pub(super) status: Option<RuntimeBluetoothStatus>,
    /// Pair New asked for a scan and no status has reported it over yet.
    pub(super) searching: bool,
}

impl NativeRunner {
    pub fn wifi_enabled(&self) -> bool {
        self.wifi_enabled
    }

    pub fn bluetooth_enabled(&self) -> bool {
        self.bluetooth.enabled
    }

    /// The connected speaker that should receive the monitor copy of the mix,
    /// while System > Bluetooth and its Audio Out are both On.
    pub fn bluetooth_audio_sink(&self) -> Option<&str> {
        if !(self.bluetooth.enabled && self.bluetooth.audio) {
            return None;
        }
        self.bluetooth
            .devices()
            .find(|device| {
                device.paired
                    && device.connected
                    && device.kind == RuntimeBluetoothDeviceKind::Audio
            })
            .map(|device| device.address.as_str())
    }
}

impl NativeBluetoothState {
    fn connected(&self, address: &str) -> bool {
        self.status.as_ref().is_some_and(|status| {
            status
                .devices
                .iter()
                .any(|device| device.address == address && device.connected)
        })
    }

    pub(super) fn pairing(&self) -> Option<&RuntimeBluetoothPairing> {
        self.status.as_ref()?.pairing.as_ref()
    }

    /// Paired devices as (address, label) menu rows.
    pub(super) fn paired_rows(&self) -> Vec<(String, String)> {
        self.devices()
            .filter(|device| device.paired)
            .map(|device| {
                let state = if device.connected { " - on" } else { "" };
                (
                    device.address.clone(),
                    format!("{}{state}", device_label(device)),
                )
            })
            .collect()
    }

    /// The host forgets an unpaired device when its search ends or a pairing fails; the ones
    /// found so far stay listed until a search reports its own list.
    fn keep_found_devices(&self, status: &mut RuntimeBluetoothStatus) {
        let Some(previous) = self
            .status
            .as_ref()
            .filter(|_| status.powered && !status.scanning)
        else {
            return;
        };
        for device in &previous.devices {
            if !device.paired
                && device.kind != RuntimeBluetoothDeviceKind::Other
                && status
                    .devices
                    .iter()
                    .all(|current| current.address != device.address)
            {
                status.devices.push(device.clone());
            }
        }
    }

    /// Unpaired keyboards and speakers found by a scan, as menu rows.
    pub(super) fn found_rows(&self) -> Vec<(String, String)> {
        self.devices()
            .filter(|device| !device.paired && device.kind != RuntimeBluetoothDeviceKind::Other)
            .map(|device| (device.address.clone(), device_label(device)))
            .collect()
    }

    fn devices(&self) -> impl Iterator<Item = &RuntimeBluetoothDevice> {
        self.status.iter().flat_map(|status| status.devices.iter())
    }
}

fn device_label(device: &RuntimeBluetoothDevice) -> String {
    format!("{} [{}]", device.name, kind_label(device.kind))
}

fn kind_label(kind: RuntimeBluetoothDeviceKind) -> &'static str {
    match kind {
        RuntimeBluetoothDeviceKind::Keyboard => "kbd",
        RuntimeBluetoothDeviceKind::Audio => "audio",
        RuntimeBluetoothDeviceKind::Other => "other",
    }
}

impl NativeRunner {
    pub(super) fn apply_bluetooth_payload(&mut self, runtime: &serde_json::Value) {
        let Some(bluetooth) = runtime.get("bluetooth") else {
            return;
        };
        if let Some(enabled) = bluetooth
            .get("enabled")
            .and_then(serde_json::Value::as_bool)
        {
            self.bluetooth.enabled = enabled;
        }
        if let Some(audio) = bluetooth.get("audio").and_then(serde_json::Value::as_bool) {
            self.bluetooth.audio = audio;
        }
    }

    /// Applies a System > Bluetooth toggle; only the radio switch reshapes the menu.
    pub(super) fn fast_bluetooth_menu_key(&mut self, key: &str) -> bool {
        let Some(value) = self.menu.value_for_key(key).map(|value| value == "true") else {
            return false;
        };
        let setting = if key == "bluetooth.enabled" {
            &mut self.bluetooth.enabled
        } else {
            &mut self.bluetooth.audio
        };
        if *setting != value {
            *setting = value;
            self.mark_system_dirty();
            if key == "bluetooth.enabled" {
                self.show_bluetooth_menu_rows();
            }
        }
        true
    }

    pub(super) fn apply_bluetooth_result(&mut self, result: RuntimeStoreResult) {
        let RuntimeStoreResult::BluetoothStatus { mut status } = result else {
            return;
        };
        let message = status.message.take();
        self.bluetooth.keep_found_devices(&mut status);
        self.bluetooth.searching = status.scanning;
        self.bluetooth.status = Some(status);
        self.show_bluetooth_menu_rows();
        if let Some(message) = message {
            self.show_toast(message);
        }
    }

    fn show_bluetooth_menu_rows(&mut self) {
        self.menu.show_bluetooth_rows(NativeBluetoothRows {
            enabled: self.bluetooth.enabled,
            audio: self.bluetooth.audio,
            paired: &self.bluetooth.paired_rows(),
            found: &self.bluetooth.found_rows(),
            searching: self.bluetooth.searching,
        });
    }

    /// Opening Pair New or pressing `Search Again` scans for up to the host's limit.
    pub(super) fn start_bluetooth_scan(&mut self) -> RuntimePlatformEffect {
        self.bluetooth.searching = true;
        self.show_bluetooth_menu_rows();
        RuntimePlatformEffect::BluetoothScan { active: true }
    }

    /// A paired device's row disconnects it while connected and connects it otherwise.
    pub(super) fn bluetooth_toggle_action(&self, address: &str) -> RuntimeBluetoothDeviceAction {
        if self.bluetooth.connected(address) {
            RuntimeBluetoothDeviceAction::Disconnect
        } else {
            RuntimeBluetoothDeviceAction::Connect
        }
    }

    pub(super) fn in_bluetooth_pair_page(&self) -> bool {
        self.menu.current_group_path().ends_with(PAIR_NEW_PATH)
    }

    pub(super) fn handle_bluetooth_pairing_input(
        &mut self,
        input: DeviceInput,
    ) -> Result<Vec<RunnerMessage>, String> {
        let cancel = matches!(
            input,
            DeviceInput::EncoderPress { ref id } if id.as_deref().unwrap_or("main") == "main"
        ) || matches!(input, DeviceInput::ButtonA { pressed } if pressed.unwrap_or(true));
        let Some(pairing) = self.bluetooth.pairing().filter(|_| cancel) else {
            return self.messages_with_snapshot();
        };
        let effect = RuntimePlatformEffect::BluetoothDevice {
            address: pairing.address.clone(),
            action: RuntimeBluetoothDeviceAction::CancelPairing,
        };
        if let Some(status) = self.bluetooth.status.as_mut() {
            status.pairing = None;
        }
        self.messages_with_effects(vec![effect])
    }
}

pub(super) fn bluetooth_pairing_display(pairing: &RuntimeBluetoothPairing) -> DisplaySnapshot {
    let mut lines = vec![pairing.name.clone()];
    match &pairing.code {
        Some(code) => {
            lines.push("Type on keyboard:".into());
            lines.push(format!("{code} + Enter"));
        }
        None => lines.push("Pairing...".into()),
    }
    lines.push("Cancel".into());
    lines.truncate(OLED_BODY_ROWS);
    let line_count = lines.len();
    DisplaySnapshot {
        body_layout: OledDisplayLayout::Rows,
        title: "Bluetooth".into(),
        lines,
        colors: vec![platform_core::palette::WHITE_RGB565; line_count],
        bar_values: vec![None; line_count],
        full_lines: vec![None; line_count],
        rows: vec![None; line_count],
        scroll: None,
        selected_row: Some(line_count.saturating_sub(1)),
    }
}
