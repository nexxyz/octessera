use crate::native_menu::PlatformAction;
use crate::protocol::{MidiPort, MidiPortDirection, RuntimeStoreResult, MIDI_INPUTS_ERROR_TITLE};

use super::NativeRunner;

/// The MIDI Out and the MIDI In list whose pick the host failed to connect, shown unmarked until
/// a status for that list says it connected; a port list refresh keeps it.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct FailedMidiPicks {
    out: bool,
    input: bool,
}

impl FailedMidiPicks {
    fn port_mut(&mut self, port: MidiPortDirection) -> &mut bool {
        match port {
            MidiPortDirection::Out => &mut self.out,
            MidiPortDirection::In => &mut self.input,
        }
    }
}

impl NativeRunner {
    pub(super) fn apply_midi_result(&mut self, result: RuntimeStoreResult) -> Result<(), String> {
        match result {
            RuntimeStoreResult::MidiListOutputsResult { outputs } => {
                self.midi_outputs = outputs;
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
                self.show_midi_port_lists();
                self.warn_when_the_midi_in_is_unplugged();
            }
            RuntimeStoreResult::MidiStatus {
                ok,
                message,
                selected_out_id,
                selected_in_id,
                port,
                answers_pick,
            } => {
                let selection_changed =
                    self.midi.output_id != selected_out_id || self.midi.input_id != selected_in_id;
                match port {
                    Some(port) => self.note_midi_port_status(port, ok, answers_pick),
                    None if !ok => self.show_toast("MIDI panic failed"),
                    None => {}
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
                if selection_changed || port.is_some() {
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
    /// A status for `port`: the host's answer to a pick, which marks the list failed or connected,
    /// or a reconnect, whose failure keeps the mark and says the port is lost.
    fn note_midi_port_status(&mut self, port: MidiPortDirection, ok: bool, answers_pick: bool) {
        let label = match port {
            MidiPortDirection::Out => "MIDI Out",
            MidiPortDirection::In => "MIDI In",
        };
        let failed = self.failed_midi_picks.port_mut(port);
        if ok {
            *failed = false;
        } else if answers_pick {
            *failed = true;
            self.show_toast(format!("{label} failed"));
        } else {
            self.show_toast(format!("{label} lost"));
        }
    }

    /// The MIDI Out and MIDI In lists with the picked port of each marked, none in a list whose
    /// pick the host failed to connect.
    fn show_midi_port_lists(&mut self) {
        let output = self
            .midi
            .output_id
            .as_deref()
            .filter(|_| !self.failed_midi_picks.out);
        let input = self
            .midi
            .input_id
            .as_deref()
            .filter(|_| !self.failed_midi_picks.input);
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

/// The listed ID of the picked port `id`, found by the boards' rule: a list can arrive after a
/// hub re-enumerates and before the board's reconnect reports the port's new ALSA address. The
/// desktop's port names carry no ALSA address, so for it this is the exact ID.
pub(super) fn listed_midi_port(ports: &[MidiPort], id: &str) -> Option<String> {
    let ids = ports.iter().map(|port| port.id.clone()).collect::<Vec<_>>();
    crate::resolve_midi_port_id(id, &ids, crate::MidiPortMatch::IgnoringAlsaAddress)
}

/// The menu rows of `ports`, `selected` marked as the picked one.
pub(super) fn midi_port_rows(
    ports: &[MidiPort],
    selected: Option<&str>,
) -> Vec<(String, String, bool)> {
    let picked = selected.and_then(|id| listed_midi_port(ports, id));
    ports
        .iter()
        .map(|port| {
            let marked = picked.as_deref() == Some(port.id.as_str());
            (port.id.clone(), port.name.clone(), marked)
        })
        .collect()
}
