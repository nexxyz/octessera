use crate::native_menu::PlatformAction;
use crate::protocol::{MidiPort, RuntimeStoreResult};

use super::NativeRunner;

impl NativeRunner {
    pub(super) fn apply_midi_result(&mut self, result: RuntimeStoreResult) -> Result<(), String> {
        match result {
            RuntimeStoreResult::MidiListOutputsResult { outputs } => {
                self.midi_outputs = outputs;
                self.show_midi_port_lists();
            }
            RuntimeStoreResult::MidiListInputsResult { inputs } => {
                self.midi_inputs = inputs;
                self.display.runtime_error_presentation = None;
                self.show_midi_port_lists();
                self.warn_when_the_midi_in_is_unplugged();
            }
            RuntimeStoreResult::MidiStatus {
                ok,
                message,
                selected_out_id,
                selected_in_id,
            } => {
                let selection_changed =
                    self.midi.output_id != selected_out_id || self.midi.input_id != selected_in_id;
                self.midi_status = Some(message.unwrap_or_else(|| {
                    if ok {
                        "MIDI ok".into()
                    } else {
                        "MIDI error".into()
                    }
                }));
                self.midi.output_id = selected_out_id;
                self.midi.input_id = selected_in_id;
                if selection_changed {
                    self.show_midi_port_lists();
                    self.mark_system_dirty();
                    self.save_system_change();
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl NativeRunner {
    /// The MIDI Out and MIDI In lists with the picked port of each marked.
    fn show_midi_port_lists(&mut self) {
        let outputs = midi_port_rows(&self.midi_outputs, self.midi.output_id.as_deref());
        self.menu
            .show_midi_ports("MIDI Out", PlatformAction::MidiOutput, &outputs);
        let inputs = midi_port_rows(&self.midi_inputs, self.midi.input_id.as_deref());
        self.menu
            .show_midi_ports("MIDI In", PlatformAction::MidiInput, &inputs);
    }

    /// The toast a MIDI Out or MIDI In pick shows: the port's name, or `off` for Disconnect.
    pub(super) fn midi_port_pick_toast(&self, output: bool, id: Option<&str>) -> String {
        let (label, ports) = if output {
            ("MIDI Out", &self.midi_outputs)
        } else {
            ("MIDI In", &self.midi_inputs)
        };
        let Some(id) = id else {
            return format!("{label} off");
        };
        let name = ports
            .iter()
            .find(|port| port.id == id)
            .map_or(id, |port| port.name.as_str());
        format!("{label}: {name}")
    }
}

/// The menu rows of `ports`, `selected` marked as the picked one.
pub(super) fn midi_port_rows(
    ports: &[MidiPort],
    selected: Option<&str>,
) -> Vec<(String, String, bool)> {
    ports
        .iter()
        .map(|port| {
            let picked = selected == Some(port.id.as_str());
            (port.id.clone(), port.name.clone(), picked)
        })
        .collect()
}
