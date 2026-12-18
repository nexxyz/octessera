//! A fake MIDI backend for the connection worker tests: fixed port names and
//! queued connect results instead of ALSA.

use super::port_identity::resolve_selected_port_id;
use playback_runtime::{midi_port_ids, MidiPortFinder, MidiSink};
use std::collections::VecDeque;

pub(super) struct TestMidiBackend {
    pub(super) output_names: Vec<String>,
    pub(super) input_names: Vec<String>,
    pub(super) selection_results: VecDeque<Result<(), String>>,
    /// When set, listing the inputs fails with this error.
    pub(super) input_list_error: Option<String>,
}

impl TestMidiBackend {
    pub(super) fn take_selection_result(
        &mut self,
        requested: Option<&str>,
        direction: &str,
        usb_midi_out_enabled: bool,
        finder: &mut MidiPortFinder,
    ) -> Result<Option<String>, String> {
        let names = if direction == "output" {
            &self.output_names
        } else {
            &self.input_names
        };
        let ids = midi_port_ids(names);
        match resolve_selected_port_id(
            requested,
            names,
            &ids,
            usb_midi_out_enabled,
            direction,
            finder,
        )? {
            None => Ok(None),
            Some(id) => self
                .selection_results
                .pop_front()
                .unwrap_or_else(|| Err("test MIDI connection result missing".into()))
                .map(|()| Some(id)),
        }
    }
}

pub(super) fn test_sink() -> MidiSink {
    Box::new(|_| Ok(()))
}
