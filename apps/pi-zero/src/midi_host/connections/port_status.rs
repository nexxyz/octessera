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
        let direction = self.direction(port);
        midi_port_status(
            port,
            result.err().or_else(|| direction.error.clone()),
            direction.selected.is_some() && !direction.connected(),
            (self.output.selected.clone(), self.input.selected.clone()),
            answers_pick,
        )
    }
}
