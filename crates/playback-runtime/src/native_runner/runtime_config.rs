use crate::protocol::RunnerMessage;
use crate::runtime::RuntimeConfig;

use super::{NativeRunner, INSTRUMENT_COUNT};

impl NativeRunner {
    fn runtime_config(&self) -> RuntimeConfig {
        // The runtime's own clock does not run under an external one, so the measured tempo,
        // which wanders in its low bits from bar to bar, would only send a new config each bar.
        let bpm = if self.transport.sync_source == super::SyncSource::External {
            self.transport.bpm
        } else {
            self.clock_bpm()
        };
        RuntimeConfig {
            bpm,
            sync_source: self.transport.sync_source.clone(),
            midi_clock_out_enabled: self.midi.clock_out_enabled,
            midi_out_enabled: self.midi.enabled
                && (self.audio_io.usb_midi_out_enabled || self.midi.output_id.is_some()),
            midi_out_internal_channels: self.midi_internal_note_channels(),
            midi_echo_guard: self.audio_io.usb_midi_out_enabled
                || self
                    .midi
                    .output_id
                    .as_deref()
                    .zip(self.midi.input_id.as_deref())
                    .is_some_and(|(output, input)| {
                        output == input || port_name(output) == port_name(input)
                    }),
        }
    }

    pub(super) fn midi_internal_note_channels(&self) -> u16 {
        if self.midi.send_instruments != super::MidiSendInstruments::All {
            return 0;
        }
        (0..INSTRUMENT_COUNT)
            .filter(|index| !self.instrument_muted(*index))
            .fold(0, |channels, index| channels | 1 << index)
    }

    pub(super) fn append_runtime_config_if_changed(&mut self, messages: &mut Vec<RunnerMessage>) {
        let config = self.runtime_config();
        if !self.audio_revisions.publish_runtime_config(&config) {
            return;
        }
        let position = messages
            .iter()
            .rposition(|message| matches!(message, RunnerMessage::RuntimeStatus { .. }))
            .unwrap_or(messages.len());
        messages.insert(position, RunnerMessage::RuntimeConfigChanged { config });
    }
}

/// The device name in a saved port ID (`name:<name>` with `#n` for a repeated name), so a MIDI In
/// and MIDI Out of one USB device, which most gear names alike, count as the same device.
fn port_name(id: &str) -> &str {
    let name = id.strip_prefix("name:").unwrap_or(id);
    match name.rsplit_once('#') {
        Some((base, repeat))
            if !repeat.is_empty() && repeat.bytes().all(|b| b.is_ascii_digit()) =>
        {
            base
        }
        _ => name,
    }
}
