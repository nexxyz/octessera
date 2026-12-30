use super::super::midi_results::midi_port_rows;
use super::super::{AudioOutputSet, NativeRunner, UsbDataRole};
use crate::native_menu::MIDI_TO_COMPUTER;

impl NativeRunner {
    pub(super) fn fast_midi_to_menu_key(&mut self) -> bool {
        let Some(value) = self
            .menu
            .value_for_key("usb.midiOutEnabled")
            .map(|value| value == MIDI_TO_COMPUTER)
        else {
            return false;
        };
        if self.audio_io.midi_to_computer != value {
            self.end_notes_on_moving_midi_ports();
            self.audio_io.midi_to_computer = value;
            if !self.audio_io.usb_data_role_available {
                self.menu.show_midi_gear_row(
                    !value,
                    &midi_port_rows(&self.midi_outputs, self.midi.output_id.as_deref()),
                    &midi_port_rows(&self.midi_inputs, self.midi.input_id.as_deref()),
                );
            }
            self.mark_system_dirty();
        }
        true
    }

    /// The notes held out on the MIDI ports, the keys a keyboard holds there and the Gate
    /// note-offs still waiting end, and the bends rest, before MIDI To or USB To moves those ports,
    /// as a MIDI Out or MIDI In pick does it.
    pub(in crate::native_runner) fn end_notes_on_moving_midi_ports(&mut self) {
        self.release_held_midi_keys();
        self.let_keyboard_go();
        self.center_bends_on_old_midi_out();
        self.pending.send_waiting_midi_note_offs = true;
    }

    pub(super) fn fast_usb_to_menu_key(&mut self) -> bool {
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
            self.menu
                .set_enum_value_for_key("usb.dataRole", self.audio_io.usb_data_role.menu_value());
            self.show_toast("Stop SD2 transfer before choosing USB Gear");
            return true;
        }
        if self.audio_io.usb_data_role != role {
            self.end_notes_on_moving_midi_ports();
            self.audio_io.usb_data_role = role;
            if role.is_host() {
                self.audio_io.audio_outputs = AudioOutputSet::from_flags(
                    self.audio_io.audio_outputs.dac(),
                    false,
                    self.audio_io.audio_outputs.hdmi(),
                )
                .expect("Jack output remains enabled");
                self.audio_io.midi_to_computer = false;
            }
            self.menu.show_usb_to_rows(
                role.is_host(),
                self.audio_io.audio_outputs.usb(),
                self.audio_io.midi_to_computer,
                &midi_port_rows(&self.midi_outputs, self.midi.output_id.as_deref()),
                &midi_port_rows(&self.midi_inputs, self.midi.input_id.as_deref()),
            );
            self.mark_system_dirty();
        }
        true
    }
}
