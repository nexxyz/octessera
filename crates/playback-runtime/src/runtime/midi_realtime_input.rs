//! Incoming MIDI realtime bytes (clock, Start, Continue, Stop) become runner transport messages.

use super::{CoreRunner, HostAdapter, PlaybackRuntime, RuntimeDispatchInput, RuntimeIngest};
use crate::protocol::{ClockArrival, HostMessage};
use std::time::{Duration, Instant};

impl PlaybackRuntime {
    pub fn handle_midi_realtime_bytes<R: CoreRunner, H: HostAdapter>(
        &mut self,
        bytes: &[u8],
        runner: &mut R,
        host: &mut H,
    ) -> Result<(), String> {
        let output = self.handle_midi_realtime_bytes_with_output(bytes, None, runner, host)?;
        self.requeue_discarded_output(&output);
        Ok(())
    }

    /// `received_at` is when the bytes arrived; clock-driven output is stamped from it.
    pub fn handle_midi_realtime_bytes_with_output<R: CoreRunner, H: HostAdapter>(
        &mut self,
        bytes: &[u8],
        received_at: Option<Instant>,
        runner: &mut R,
        host: &mut H,
    ) -> Result<RuntimeIngest, String> {
        self.sequenced_at = received_at.and_then(|at| at.checked_add(self.sequenced_delay));
        let output = self.dispatch_midi_realtime_bytes(bytes, received_at, runner, host);
        self.sequenced_at = None;
        output
    }

    /// The clocks of one read arrived together, at `received_at`.
    fn dispatch_midi_realtime_bytes<R: CoreRunner, H: HostAdapter>(
        &mut self,
        bytes: &[u8],
        received_at: Option<Instant>,
        runner: &mut R,
        host: &mut H,
    ) -> Result<RuntimeIngest, String> {
        let mut output = RuntimeIngest::default();
        let arrival = received_at.map(|at| ClockArrival {
            at,
            apart: Duration::ZERO,
        });
        let mut clock_pulses = 0_u32;
        for byte in bytes {
            let message = match *byte {
                0xF8 => {
                    clock_pulses = clock_pulses.saturating_add(1);
                    continue;
                }
                0xFA => HostMessage::MidiRealtimeStart,
                0xFB => HostMessage::MidiRealtimeContinue,
                0xFC => HostMessage::MidiRealtimeStop,
                _ => continue,
            };
            if self.config.midi_echo_guard
                && self
                    .sent_midi_notes
                    .is_transport_echo(*byte, received_at.unwrap_or_else(|| host.now()))
            {
                continue;
            }
            if clock_pulses > 0 {
                output.merge(self.dispatch(
                    RuntimeDispatchInput::HostMessage(HostMessage::MidiRealtimeClock {
                        pulses: clock_pulses,
                        arrival,
                    }),
                    runner,
                    host,
                )?);
                clock_pulses = 0;
            }
            output.merge(self.dispatch(
                RuntimeDispatchInput::HostMessage(message),
                runner,
                host,
            )?);
        }

        if clock_pulses > 0 {
            output.merge(self.dispatch(
                RuntimeDispatchInput::HostMessage(HostMessage::MidiRealtimeClock {
                    pulses: clock_pulses,
                    arrival,
                }),
                runner,
                host,
            )?);
        }
        Ok(output)
    }
}
