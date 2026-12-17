use super::super::midi_results::midi_port_rows;
use super::super::{AudioOutputSet, NativeRunner, UsbDataRole};

impl NativeRunner {
    pub(super) fn fast_usb_midi_out_menu_key(&mut self) -> bool {
        let Some(value) = self
            .menu
            .value_for_key("usb.midiOutEnabled")
            .map(|value| value == "true")
        else {
            return false;
        };
        if self.audio_io.usb_midi_out_enabled != value {
            self.end_notes_on_usb_midi_ports();
            self.audio_io.usb_midi_out_enabled = value;
            if value {
                self.midi_picks
                    .picked(crate::protocol::MidiPortDirection::Out);
                self.midi_picks
                    .picked(crate::protocol::MidiPortDirection::In);
            }
            self.mark_system_dirty();
        }
        true
    }

    /// The notes held out on the MIDI ports, the keys a keyboard holds there and the Gate
    /// note-offs still waiting end before a USB switch moves those ports, as a MIDI Out or
    /// MIDI In pick ends them.
    pub(in crate::native_runner) fn end_notes_on_usb_midi_ports(&mut self) {
        self.release_held_midi_keys();
        self.release_keyboard_notes(false);
        self.pending.send_waiting_midi_note_offs = true;
    }

    pub(super) fn fast_usb_data_role_menu_key(&mut self) -> bool {
        let Some(value) = self.menu.value_for_key("usb.dataRole") else {
            return false;
        };
        let Some(role) = UsbDataRole::from_menu_value(&value) else {
            return false;
        };
        if self.menu.state.editing {
            return true;
        }
        if self.audio_io.usb_data_role_available
            && role.is_host()
            && self.display.usb_sd_transfer_modal.is_some()
        {
            let current_role = match self.audio_io.usb_data_role {
                UsbDataRole::Gadget => "Gadget",
                UsbDataRole::Host => "Host",
            };
            self.menu
                .set_enum_value_for_key("usb.dataRole", current_role);
            self.show_toast("Stop SD2 transfer before selecting Host");
            return true;
        }
        if self.audio_io.usb_data_role != role {
            self.end_notes_on_usb_midi_ports();
            self.audio_io.usb_data_role = role;
            if role.is_host() {
                self.audio_io.audio_outputs = AudioOutputSet::from_flags(
                    self.audio_io.audio_outputs.dac(),
                    false,
                    self.audio_io.audio_outputs.hdmi(),
                )
                .expect("Jack output remains enabled");
                self.audio_io.usb_midi_out_enabled = false;
            }
            self.menu.show_usb_role_rows(
                role.is_host(),
                self.audio_io.audio_outputs.usb(),
                self.audio_io.usb_midi_out_enabled,
                &midi_port_rows(&self.midi_outputs, self.midi.output_id.as_deref()),
                &midi_port_rows(&self.midi_inputs, self.midi.input_id.as_deref()),
            );
            self.mark_system_dirty();
        }
        true
    }
}
