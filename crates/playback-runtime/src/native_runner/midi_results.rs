use crate::native_menu::PlatformAction;
use crate::protocol::{MidiPort, MidiPortDirection, RuntimeStoreResult, MIDI_INPUTS_ERROR_TITLE};

use super::NativeRunner;

/// The MIDI Out and the MIDI In pick, each waiting for its answer or failed to connect. A switch
/// of USB MIDI to on counts as a pick too: the host reports each gadget direction once after it,
/// unless a pick asked after the switch answers first.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct MidiPicks {
    out: MidiPick,
    input: MidiPick,
}

#[derive(Clone, Copy, Debug, Default)]
struct MidiPick {
    waiting: bool,
    gadget_report_due: bool,
    failed: bool,
}

impl MidiPicks {
    pub(super) fn picked(&mut self, port: MidiPortDirection) {
        let pick = self.pick_mut(port);
        pick.waiting = true;
        pick.gadget_report_due = false;
    }

    pub(super) fn usb_midi_switched_on(&mut self) {
        self.out.gadget_report_due = true;
        self.input.gadget_report_due = true;
    }

    fn pick_mut(&mut self, port: MidiPortDirection) -> &mut MidiPick {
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
                self.midi_picks.out.failed = false;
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
                self.midi_picks.input.failed = false;
                self.show_midi_port_lists();
                self.warn_when_the_midi_in_is_unplugged();
            }
            RuntimeStoreResult::MidiStatus {
                ok,
                message,
                selected_out_id,
                selected_in_id,
                port,
            } => {
                let selection_changed =
                    self.midi.output_id != selected_out_id || self.midi.input_id != selected_in_id;
                match port {
                    Some(port) => self.note_midi_port_status(port, ok),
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
    /// A status for `port`: the answer to its pick when one waits, which marks it failed or
    /// connected, else a reconnect, whose failure keeps the mark and says the port is lost.
    fn note_midi_port_status(&mut self, port: MidiPortDirection, ok: bool) {
        let label = match port {
            MidiPortDirection::Out => "MIDI Out",
            MidiPortDirection::In => "MIDI In",
        };
        let pick = self.midi_picks.pick_mut(port);
        if std::mem::take(&mut pick.waiting) || std::mem::take(&mut pick.gadget_report_due) {
            pick.failed = !ok;
            if !ok {
                self.show_toast(format!("{label} failed"));
            }
        } else if ok {
            pick.failed = false;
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
            .filter(|_| !self.midi_picks.out.failed);
        let input = self
            .midi
            .input_id
            .as_deref()
            .filter(|_| !self.midi_picks.input.failed);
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
