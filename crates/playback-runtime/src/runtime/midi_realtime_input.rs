//! Incoming MIDI realtime bytes (clock, Start, Continue, Stop) become runner transport messages.

use super::{CoreRunner, HostAdapter, PlaybackRuntime, RuntimeDispatchInput, RuntimeIngest};
use crate::midi_port_status::keyboard_gone;
use crate::protocol::{ClockArrival, HostMessage};
use std::time::{Duration, Instant};

/// A device that sends Active Sensing sends it or something else at least every 300 ms; a longer
/// silence means the cable or the device is gone (MIDI 1.0).
const ACTIVE_SENSING_TIMEOUT: Duration = Duration::from_millis(300);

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
        let heard_at = received_at.unwrap_or_else(|| host.now());
        let mut clock_pulses = 0_u32;
        for byte in bytes {
            let message = match *byte {
                0xF8 => {
                    self.midi_in_is_there(heard_at);
                    clock_pulses = clock_pulses.saturating_add(1);
                    continue;
                }
                0xFA => HostMessage::MidiRealtimeStart,
                0xFB => HostMessage::MidiRealtimeContinue,
                0xFC => HostMessage::MidiRealtimeStop,
                0xFE => {
                    self.active_sensing_at = Some(heard_at);
                    continue;
                }
                _ => {
                    self.midi_in_is_there(heard_at);
                    continue;
                }
            };
            if self.sent_midi_notes.is_transport_echo(*byte, heard_at) {
                continue;
            }
            self.midi_in_is_there(heard_at);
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

    /// MIDI In sent something other than what Octessera just sent, which shows a device that sends
    /// Active Sensing is still there.
    pub(super) fn midi_in_is_there(&mut self, now: Instant) {
        if let Some(sensed_at) = &mut self.active_sensing_at {
            *sensed_at = now;
        }
    }

    /// Once MIDI In has sent Active Sensing, its silence for longer than the timeout lets its
    /// held Notes In keys up and its wheels rest, as an unplugged keyboard does.
    pub(super) fn release_keys_when_active_sensing_stops<R: CoreRunner, H: HostAdapter>(
        &mut self,
        runner: &mut R,
        host: &mut H,
    ) -> Result<RuntimeIngest, String> {
        let mut output = RuntimeIngest::default();
        let Some(sensed_at) = self.active_sensing_at else {
            return Ok(output);
        };
        if host.now().saturating_duration_since(sensed_at) <= ACTIVE_SENSING_TIMEOUT {
            return Ok(output);
        }
        self.active_sensing_at = None;
        for (channel, controller) in keyboard_gone() {
            output.merge(self.dispatch_inner(
                RuntimeDispatchInput::HostMessage(HostMessage::MidiControlChange {
                    channel,
                    controller,
                    value: 0,
                    detail: 0,
                }),
                runner,
                host,
            )?);
        }
        Ok(output)
    }
}
