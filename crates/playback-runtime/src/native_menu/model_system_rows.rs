//! Live connection, HDMI mode, Auto Map and draft name changes update their System rows in
//! place: a full menu rebuild costs hundreds of milliseconds on the boards, almost all of it in
//! the Link parameter pickers.

use super::model_search::find_item_by_key_mut;
use super::section_labels::SYSTEM_LABEL;
use super::system::aux_priority_item;
use super::system_bluetooth::bluetooth_group;
use super::system_io::{
    audio_out_group, hdmi_cycle_measures_item, midi_gear_group, midi_ports_group,
    midi_ports_key_prefix, midi_to_item, sd_transfer_start_item, usb_audio_item, MIDI_GEAR_LABEL,
    MIDI_TO_KEY,
};
use super::{
    NativeBluetoothRows, NativeMenuItem, NativeMenuModel, NativeMenuValue, PlatformAction,
};

impl NativeMenuModel {
    /// The Raspberry's `USB Gear` shows MIDI Gear; its `Computer` shows USB Audio, MIDI To
    /// and SD2 Start Transfer.
    pub fn show_usb_to_rows(
        &mut self,
        host_role: bool,
        usb_audio: bool,
        midi_to_computer: bool,
        midi_outputs: &[(String, String, bool)],
        midi_inputs: &[(String, String, bool)],
    ) {
        let open_path = self.open_path_rows();
        if let Some(audio) = self.system_group_containing("audioOutputs.hdmi") {
            audio
                .children
                .retain(|item| !has_key(item, "audioOutputs.usb"));
            if !host_role {
                let after_master = audio
                    .children
                    .iter()
                    .position(|item| has_key(item, "masterVolume"))
                    .map_or(0, |index| index + 1);
                audio
                    .children
                    .insert(after_master, usb_audio_item(usb_audio));
            }
            self.navigation_memory.remove("Menu > System > Audio");
        }
        if let Some(midi) = self.system_group_containing("midiEnabled") {
            midi.children
                .retain(|item| item.label != MIDI_GEAR_LABEL && !has_key(item, MIDI_TO_KEY));
            let rows = if host_role {
                midi_gear_group(midi_outputs, midi_inputs)
            } else {
                midi_to_item(midi_to_computer, true)
            };
            let after_notes_rows = midi
                .children
                .iter()
                .position(|item| has_key(item, "midi.notesInTranspose"))
                .map_or(midi.children.len(), |index| index + 1);
            midi.children.insert(after_notes_rows, rows);
        }
        if let Some(sd) = self.system_group_containing("usb.sdTransferStop") {
            sd.children
                .retain(|item| !has_key(item, "usb.sdTransferStart"));
            if !host_role {
                sd.children.insert(0, sd_transfer_start_item());
            }
        }
        self.keep_open_path(&open_path);
    }

    /// MIDI Gear sits right after the Orange's MIDI To while that is `MIDI Gear`.
    pub fn show_midi_gear_row(
        &mut self,
        shown: bool,
        midi_outputs: &[(String, String, bool)],
        midi_inputs: &[(String, String, bool)],
    ) {
        let open_path = self.open_path_rows();
        if let Some(midi) = self.system_group_containing(MIDI_TO_KEY) {
            midi.children.retain(|item| item.label != MIDI_GEAR_LABEL);
            if shown {
                let after_midi_to = midi
                    .children
                    .iter()
                    .position(|item| has_key(item, MIDI_TO_KEY))
                    .map_or(midi.children.len(), |index| index + 1);
                midi.children
                    .insert(after_midi_to, midi_gear_group(midi_outputs, midi_inputs));
            }
            self.keep_open_path(&open_path);
        }
    }

    pub fn show_bluetooth_rows(&mut self, rows: NativeBluetoothRows<'_>) {
        let open_path = self.open_path_rows();
        if let Some(bluetooth) = self.system_group_containing("bluetooth.enabled") {
            *bluetooth = bluetooth_group(rows);
            self.keep_open_path(&open_path);
        }
    }

    pub fn show_saved_copies(&mut self, copies: &[(String, String)]) {
        let open_path = self.open_path_rows();
        if let Some(group) = self.system_group_containing("savedCopy.refresh") {
            *group = super::system_maintenance::saved_copies_group(copies);
            self.keep_open_path(&open_path);
        }
    }

    pub fn show_midi_ports(
        &mut self,
        label: &str,
        action: fn(Option<String>) -> PlatformAction,
        ports: &[(String, String, bool)],
    ) {
        let open_path = self.open_path_rows();
        let prefix = midi_ports_key_prefix(action);
        if let Some(group) = self.system_group_containing(&format!("{prefix}.none")) {
            *group = midi_ports_group(label, action, ports);
            self.keep_open_path(&open_path);
        }
    }

    pub fn show_audio_out(&mut self, outputs: &[(String, String, bool)]) {
        let open_path = self.open_path_rows();
        if let Some(group) = self.system_group_containing("audio.output.none") {
            *group = audio_out_group(outputs);
            self.keep_open_path(&open_path);
        }
    }

    pub fn show_hdmi_cycle_row(&mut self, cycle_measures: Option<u8>) {
        let open_path = self.open_path_rows();
        if let Some(hdmi) = self.system_group_containing("hdmi.mode") {
            hdmi.children
                .retain(|item| !has_key(item, "hdmi.cycleMeasures"));
            if let Some(measures) = cycle_measures {
                hdmi.children.insert(1, hdmi_cycle_measures_item(measures));
            }
            self.keep_open_path(&open_path);
        }
    }

    /// Aux Priority sits right after Auto Map while Auto Map is on.
    pub fn show_aux_priority_row(&mut self, priority: Option<crate::native_runner::AuxPriority>) {
        let open_path = self.open_path_rows();
        if let Some(controls) = self.system_group_containing("auxAutoMapEnabled") {
            controls
                .children
                .retain(|item| !has_key(item, "auxPriority"));
            if let Some(priority) = priority {
                let index = controls
                    .children
                    .iter()
                    .position(|item| has_key(item, "auxAutoMapEnabled"))
                    .map_or(0, |index| index + 1);
                controls.children.insert(index, aux_priority_item(priority));
            }
            self.keep_open_path(&open_path);
        }
    }

    /// Save As > Name and Rename > New Name edit the one draft name: both show it, and the row
    /// being edited keeps its text cursor.
    pub fn show_preset_draft_name(&mut self, name: &str) {
        for group in ["preset.library.saveAs", "preset.library.rename"] {
            let row = find_item_by_key_mut(&mut self.root, group).and_then(|group| {
                group
                    .children
                    .iter_mut()
                    .find(|item| has_key(item, "system.draftName"))
            });
            if let Some(NativeMenuItem {
                value: NativeMenuValue::Text { value, cursor, .. },
                ..
            }) = row
            {
                if value != name {
                    *value = name.into();
                    *cursor = (*cursor).min(value.chars().count());
                }
            }
        }
    }

    fn system_group_containing(&mut self, key: &str) -> Option<&mut NativeMenuItem> {
        let system = self
            .root
            .children
            .iter_mut()
            .find(|item| item.label == SYSTEM_LABEL)?;
        group_containing(system, key)
    }
}

fn has_key(item: &NativeMenuItem, key: &str) -> bool {
    item.key.as_deref() == Some(key)
}

fn group_containing<'a>(node: &'a mut NativeMenuItem, key: &str) -> Option<&'a mut NativeMenuItem> {
    if node.children.iter().any(|child| has_key(child, key)) {
        return Some(node);
    }
    node.children
        .iter_mut()
        .find_map(|child| group_containing(child, key))
}
