use crate::native_menu::PlatformAction;
use crate::protocol::{MidiPort, RuntimeStoreResult, MIDI_INPUTS_ERROR_TITLE};

use super::NativeRunner;

/// A MIDI Out or MIDI In pick the host has yet to answer, and which list's pick it failed to
/// connect.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct MidiPicks {
    pending: Option<MidiPortList>,
    out_failed: bool,
    in_failed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum MidiPortList {
    Out,
    In,
}

impl MidiPicks {
    pub(super) fn picked(&mut self, list: Option<MidiPortList>) {
        self.pending = list;
    }
}

impl NativeRunner {
    pub(super) fn apply_midi_result(&mut self, result: RuntimeStoreResult) -> Result<(), String> {
        match result {
            RuntimeStoreResult::MidiListOutputsResult { outputs } => {
                self.midi_outputs = outputs;
                self.midi_picks.out_failed = false;
                self.show_midi_port_lists();
            }
            RuntimeStoreResult::MidiListInputsResult { inputs } => {
                self.midi_inputs = inputs;
                if self
                    .display
                    .runtime_error_presentation
                    .as_ref()
                    .is_some_and(|shown| shown.title == MIDI_INPUTS_ERROR_TITLE)
                {
                    self.display.runtime_error_presentation = None;
                }
                self.midi_picks.in_failed = false;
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
                let answered = self.midi_picks.pending.take();
                match answered {
                    Some(MidiPortList::Out) => self.midi_picks.out_failed = !ok,
                    Some(MidiPortList::In) => self.midi_picks.in_failed = !ok,
                    None => {}
                }
                if !ok {
                    match answered {
                        Some(MidiPortList::Out) => self.show_toast("MIDI Out failed"),
                        Some(MidiPortList::In) => self.show_toast("MIDI In failed"),
                        None => {}
                    }
                }
                self.midi_status = Some(message.unwrap_or_else(|| {
                    if ok {
                        "MIDI ok".into()
                    } else {
                        "MIDI error".into()
                    }
                }));
                self.midi.output_id = selected_out_id;
                self.midi.input_id = selected_in_id;
                if selection_changed || answered.is_some() {
                    self.show_midi_port_lists();
                }
                if selection_changed {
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
    /// The MIDI Out and MIDI In lists with the picked port of each marked, none in a list whose
    /// pick the host failed to connect.
    fn show_midi_port_lists(&mut self) {
        let output = self
            .midi
            .output_id
            .as_deref()
            .filter(|_| !self.midi_picks.out_failed);
        let input = self
            .midi
            .input_id
            .as_deref()
            .filter(|_| !self.midi_picks.in_failed);
        let outputs = midi_port_rows(&self.midi_outputs, output);
        let inputs = midi_port_rows(&self.midi_inputs, input);
        self.menu
            .show_midi_ports("MIDI Out", PlatformAction::MidiOutput, &outputs);
        self.menu
            .show_midi_ports("MIDI In", PlatformAction::MidiInput, &inputs);
    }
}

/// The toast a pick from the `label` list shows: the port's name, or `off` for Disconnect.
pub(super) fn midi_port_pick_toast(label: &str, ports: &[MidiPort], id: Option<&str>) -> String {
    let Some(id) = id else {
        return format!("{label} off");
    };
    let name = ports
        .iter()
        .find(|port| port.id == id)
        .map_or(id, |port| port.name.as_str());
    format!("{label}: {name}")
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
