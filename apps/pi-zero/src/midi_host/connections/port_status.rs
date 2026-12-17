//! What the MIDI connection worker reports for a port: a pick's answer for its own port, and a
//! reconnect's for the port it reconnected.

use super::MidiConnections;
use playback_runtime::{MidiPortDirection, RuntimeStoreResult};

impl MidiConnections {
    /// The answer to a pick of `port`: its own result and connection only.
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

    /// Whether `port` connected after `result`: its error, else in USB MIDI gadget mode whether
    /// its gadget direction is up, else whether its remembered MIDI Host port is plugged in.
    fn port_status(
        &self,
        result: Result<(), String>,
        port: MidiPortDirection,
    ) -> (bool, Option<String>) {
        let (id, connected, error, direction) = match port {
            MidiPortDirection::Out => (
                &self.host_midi_output_id,
                self.midi_output_connected,
                &self.midi_output_error,
                "output",
            ),
            MidiPortDirection::In => (
                &self.host_midi_input_id,
                self.midi_input_connected(),
                &self.midi_input_error,
                "input",
            ),
        };
        if let Some(message) = result.err().or_else(|| error.clone()) {
            return (false, Some(message));
        }
        if self.usb_midi_out_enabled {
            return match connected {
                true => (true, None),
                false => (
                    false,
                    Some(format!("USB MIDI gadget {direction} not connected")),
                ),
            };
        }
        if id.is_some() && !connected {
            return (true, Some("not connected".into()));
        }
        (true, None)
    }

    /// A remembered MIDI Host port that is not plugged in, so it stays selected but unconnected.
    fn remembered_host_port_missing(&self) -> bool {
        let missing = |id: &Option<String>, connected: bool, error: &Option<String>| {
            id.is_some() && !connected && error.is_none()
        };
        missing(
            &self.host_midi_output_id,
            self.midi_output_connected,
            &self.midi_output_error,
        ) || missing(
            &self.host_midi_input_id,
            self.midi_input_connected(),
            &self.midi_input_error,
        )
    }

    /// A MIDI Host reconnect's status after `result`: its error, else whether a remembered port
    /// is still unplugged.
    pub(super) fn reconnect_status(&self, result: Result<(), String>) -> (bool, Option<String>) {
        match result {
            Err(error) => (false, Some(error)),
            Ok(()) if self.remembered_host_port_missing() => (true, Some("not connected".into())),
            Ok(()) => (true, None),
        }
    }
}
