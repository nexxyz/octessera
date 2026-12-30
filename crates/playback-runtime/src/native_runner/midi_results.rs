use crate::native_menu::PlatformAction;
use crate::protocol::{MidiPort, MidiPortDirection, RuntimeStoreResult, MIDI_INPUTS_ERROR_TITLE};

use super::NativeRunner;

/// What the host last reported about the picked ports: the MIDI Out and the MIDI In list whose
/// pick it failed to connect, shown unmarked until a status for that list says it connected (a
/// port list refresh keeps it), and why its last MIDI In status says the port is not connected,
/// as Play's clock warning words it (`None` before the first status and while connected).
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct MidiPortReports {
    out_failed: bool,
    in_failed: bool,
    pub(super) in_down: Option<&'static str>,
}

impl MidiPortReports {
    fn failed_mut(&mut self, port: MidiPortDirection) -> &mut bool {
        match port {
            MidiPortDirection::Out => &mut self.out_failed,
            MidiPortDirection::In => &mut self.in_failed,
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
                self.warn_when_the_midi_in_is_down();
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
                    Some(port) => {
                        let connected = ok && message.is_none();
                        self.note_midi_port_status(port, ok, connected, answers_pick);
                    }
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
    /// or a reconnect, whose failure keeps the mark and says the port is lost. Either says whether
    /// the port is `connected`.
    fn note_midi_port_status(
        &mut self,
        port: MidiPortDirection,
        ok: bool,
        connected: bool,
        answers_pick: bool,
    ) {
        let label = match port {
            MidiPortDirection::Out => {
                if connected {
                    self.queue_slot_bends();
                    self.send_filters_to_new_midi_out();
                }
                "MIDI Out"
            }
            MidiPortDirection::In => {
                self.midi_port_reports.in_down = match (ok, connected) {
                    (false, _) => Some("No clock: MIDI In failed"),
                    (true, false) => Some("No clock: MIDI In unplugged"),
                    (true, true) => None,
                };
                "MIDI In"
            }
        };
        let failed = self.midi_port_reports.failed_mut(port);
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
            .filter(|_| !self.midi_port_reports.out_failed);
        let input = self
            .midi
            .input_id
            .as_deref()
            .filter(|_| !self.midi_port_reports.in_failed);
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

/// The menu rows of `ports`, `selected` marked as the picked one. The host reports the ID of the
/// port it connected, so only that exact ID is marked.
pub(super) fn midi_port_rows(
    ports: &[MidiPort],
    selected: Option<&str>,
) -> Vec<(String, String, bool)> {
    ports
        .iter()
        .map(|port| {
            let marked = selected == Some(port.id.as_str());
            (port.id.clone(), port.name.clone(), marked)
        })
        .collect()
}
