//! What the MIDI connection worker reports for a port: a pick's answer for its own port, and a
//! reconnect's for the port it reconnected.

use super::MidiConnections;
use playback_runtime::{midi_port_status, MidiPortDirection, RuntimeStoreResult};

impl MidiConnections {
    /// The status of `port` after a pick or a reconnect: its own result and connection only,
    /// `answers_pick` for a pick's answer. A USB MIDI gadget direction that is not up always has
    /// its error.
    pub(super) fn status_result(
        &self,
        result: Result<(), String>,
        port: MidiPortDirection,
        answers_pick: bool,
    ) -> RuntimeStoreResult {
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
        midi_port_status(
            port,
            result.err().or_else(|| error.clone()),
            id.is_some() && !connected,
            (
                self.host_midi_output_id.clone(),
                self.host_midi_input_id.clone(),
            ),
            answers_pick,
        )
    }
}
