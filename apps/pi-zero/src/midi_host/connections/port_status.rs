//! What the MIDI connection worker reports for a port: a pick's answer for its own port, and a
//! reconnect's for the port it reconnected.

use super::MidiConnections;
use playback_runtime::{MidiPortDirection, RuntimeStoreResult};

impl MidiConnections {
    /// The status of `port` after a pick or a reconnect: its own result and connection only.
    pub(super) fn status_result(
        &self,
        result: Result<(), String>,
        port: MidiPortDirection,
    ) -> RuntimeStoreResult {
        let (ok, message) = self.port_status(result, port);
        self.midi_status(ok, message, port)
    }

    pub(super) fn midi_status(
        &self,
        ok: bool,
        message: Option<String>,
        port: MidiPortDirection,
    ) -> RuntimeStoreResult {
        RuntimeStoreResult::MidiStatus {
            ok,
            message,
            selected_out_id: self.host_midi_output_id.clone(),
            selected_in_id: self.host_midi_input_id.clone(),
            port: Some(port),
        }
    }

    /// Whether `port` connected after `result`: its error, else whether its remembered MIDI Host
    /// port is plugged in. A USB MIDI gadget direction that is not up always has its error.
    pub(super) fn port_status(
        &self,
        result: Result<(), String>,
        port: MidiPortDirection,
    ) -> (bool, Option<String>) {
        let (id, connected, error) = match port {
            MidiPortDirection::Out => (
                &self.host_midi_output_id,
                self.midi_output_connected,
                &self.midi_output_error,
            ),
            MidiPortDirection::In => (
                &self.host_midi_input_id,
                self.midi_input_connected(),
                &self.midi_input_error,
            ),
        };
        if let Some(message) = result.err().or_else(|| error.clone()) {
            return (false, Some(message));
        }
        if id.is_some() && !connected {
            return (true, Some("not connected".into()));
        }
        (true, None)
    }
}
