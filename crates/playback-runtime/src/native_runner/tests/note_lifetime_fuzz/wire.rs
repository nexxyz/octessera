//! The stall run's MIDI out: what the runner plays goes through a `PlaybackRuntime` to a host's
//! timed sender, its clock reads as the runtime's own clock or an external one brings them, so
//! each One-Shot MIDI note's gate on the wire can be held to the Gate the runner gave it.

use super::super::*;
use crate::protocol::ClockArrival;
use crate::runtime::{CoreRunner, RuntimeConfig};
use crate::tests::support::FakeHost;
use crate::PlaybackRuntime;
use std::time::{Duration, Instant};

pub(super) struct Wire {
    runtime: PlaybackRuntime,
    host: FakeHost,
    /// Every message on the wire: when it leaves the sender, its bytes, and for a One-Shot
    /// note-on the Gate the runner gave it, in ms.
    sent: Vec<(Instant, [u8; 3], Option<u32>)>,
    /// When the runtime ran, each time handing the sender the note-offs fallen due by then.
    wakes: Vec<Instant>,
}

/// The runner, as the runtime sends it host messages, keeping every answer for the sinks.
struct Heard<'a> {
    runner: &'a mut NativeRunner,
    messages: Vec<RunnerMessage>,
}

impl CoreRunner for Heard<'_> {
    fn send(&mut self, message: HostMessage) -> Result<Vec<RunnerMessage>, String> {
        let messages = self.runner.send(message)?;
        self.messages.extend(messages.iter().cloned());
        Ok(messages)
    }

    fn send_system_store_result(
        &mut self,
        message: HostMessage,
    ) -> Result<(Vec<RunnerMessage>, Option<RuntimeStoreResult>), String> {
        let answer = CoreRunner::send_system_store_result(&mut *self.runner, message)?;
        self.messages.extend(answer.0.iter().cloned());
        Ok(answer)
    }
}

impl Wire {
    /// A runtime and host for `runner`, its MIDI out to a port, the host's clock at `origin`.
    pub(super) fn new(runner: &mut NativeRunner, origin: Instant) -> Self {
        runner.midi.output_id = Some("out-1".into());
        let runtime = PlaybackRuntime::new(RuntimeConfig {
            bpm: runner.clock_bpm(),
            sync_source: runner.transport.sync_source.clone(),
            midi_out_internal_channels: 0,
            ..RuntimeConfig::default()
        });
        let host = FakeHost {
            clock: Some(origin),
            ..FakeHost::default()
        };
        Self {
            runtime,
            host,
            sent: Vec::new(),
            wakes: Vec::new(),
        }
    }

    /// Hands the runtime what a call other than a clock read played.
    pub(super) fn ingest(&mut self, messages: &[RunnerMessage]) {
        let before = self.host.midi_messages.len();
        self.runtime
            .ingest_runner_messages(messages.to_vec(), &mut self.host)
            .unwrap();
        self.wire(before, messages);
    }

    /// A clock read of `pulses` through the runtime: on the internal clock the runtime's own
    /// clock moves on until they are due, on an external one the host clock moves on to `now`
    /// and the read's clocks arrive as `arrival` says. Returns what the runner played.
    pub(super) fn read(
        &mut self,
        runner: &mut NativeRunner,
        pulses: u32,
        arrival: ClockArrival,
        now: Instant,
    ) -> Vec<RunnerMessage> {
        let before = self.host.midi_messages.len();
        let from = runner.transport.current_ppqn_pulse;
        let mut heard = Heard {
            runner: &mut *runner,
            messages: Vec::new(),
        };
        let clock = self.host.clock.unwrap();
        let internal = self.runtime.config().sync_source == SyncSource::Internal;
        if internal {
            let pulse = Duration::from_secs_f64(60.0 / (24.0 * self.runtime.config().bpm));
            let until = self.runtime.time_until_next_pulse().unwrap();
            let elapsed = until + pulse * (pulses - 1) + Duration::from_micros(1);
            self.host.clock = Some(clock + elapsed);
            let runtime = &mut self.runtime;
            runtime
                .advance_duration(elapsed, &mut heard, &mut self.host)
                .unwrap();
        } else {
            let elapsed = now.saturating_duration_since(clock);
            self.host.clock = Some(clock.max(now));
            let runtime = &mut self.runtime;
            runtime
                .advance_duration(elapsed, &mut heard, &mut self.host)
                .unwrap();
            let message = HostMessage::MidiRealtimeClock {
                pulses,
                arrival: Some(arrival),
            };
            runtime
                .dispatch_host_message(message, &mut heard, &mut self.host)
                .unwrap();
        }
        let messages = heard.messages;
        if internal {
            let played = runner.transport.current_ppqn_pulse - from;
            assert_eq!(
                played,
                u64::from(pulses),
                "the runtime played {played} pulses"
            );
        }
        self.wire(before, &messages);
        messages
    }

    /// Notes when each message the host got from `before` on leaves the sender: at its stamp, or
    /// at once when that is past. Each note-on on the wire is the runner's next note-on of its
    /// key in `messages`, in order, so a Notes Thru or Hold note-on, with no length, bounds
    /// nothing; a One-Shot's takes the length the runner gave it, which the sinks hold to the set
    /// Gate, Duration or Arp turn: an Arp turn's own length may outlast the Gate.
    fn wire(&mut self, before: usize, messages: &[RunnerMessage]) {
        let mut gates = messages
            .iter()
            .flat_map(|message| match message {
                RunnerMessage::MidiEvents { events } => &events[..],
                _ => &[],
            })
            .filter_map(|event| match *event {
                MusicalEvent::NoteOn {
                    channel,
                    note,
                    duration_ms,
                    ..
                } => Some(((channel & 15, note), duration_ms)),
                _ => None,
            })
            .collect::<Vec<_>>();
        let now = self.host.clock.unwrap();
        self.wakes.push(now);
        let host = &self.host;
        for (bytes, at) in host.midi_messages[before..]
            .iter()
            .zip(&host.midi_message_at[before..])
        {
            let mut message = [0; 3];
            for (byte, sent) in message.iter_mut().zip(bytes) {
                *byte = *sent;
            }
            let gate = (bytes[0] & 0xF0 == 0x90)
                .then(|| {
                    let key = (bytes[0] & 15, bytes[1]);
                    let index = gates.iter().position(|(note, _)| *note == key)?;
                    gates.remove(index).1
                })
                .flatten();
            self.sent
                .push((at.map_or(now, |at| at.max(now)), message, gate));
        }
    }

    /// Every One-Shot MIDI note leaves the wire within its Gate: its note-off, a later note-off
    /// of its key or All Notes Off on its channel goes out no later than its Gate after its
    /// note-on did, or, when the runtime did not run then, as a stall or a catch-up read keeps it
    /// from running, as soon as it ran again. A note-on of a key still sounding, as a live
    /// note-on, which leaves at once, can overtake a sequenced one, which waits for its stamp,
    /// strikes it again: the key may then sound until the later of the two Gates ends, and a
    /// Hold note-on keeps it sounding until its own note-off.
    pub(super) fn assert_gates_held(&self, seed: u64) {
        let mut sent = self.sent.clone();
        sent.sort_by_key(|(at, ..)| *at);
        let mut sounding = std::collections::BTreeMap::new();
        let mut long = Vec::new();
        let mut ended_one_shots = 0;
        for (at, [status, data, value], gate) in sent {
            let channel = status & 15;
            let ended = match status & 0xF0 {
                0x90 if value > 0 => {
                    let key = (channel, data);
                    match gate {
                        Some(gate) => {
                            let due = at + Duration::from_millis(u64::from(gate));
                            let (on, until) = sounding.get(&key).copied().unwrap_or((at, due));
                            sounding.insert(key, (on, until.max(due)));
                        }
                        None => {
                            sounding.remove(&key);
                        }
                    }
                    continue;
                }
                0x80 | 0x90 => vec![(channel, data)],
                0xB0 if [120, 123].contains(&data) => sounding
                    .keys()
                    .filter(|(sounded, _)| *sounded == channel)
                    .copied()
                    .collect(),
                _ => continue,
            };
            for key in ended {
                let Some((on, due)) = sounding.remove(&key) else {
                    continue;
                };
                ended_one_shots += 1;
                let woke = self.wakes[self.wakes.partition_point(|wake| *wake < due)..]
                    .first()
                    .copied();
                if at > due && Some(at) > woke {
                    let (length, gate) = (at - on, due - on);
                    long.push(format!(
                        "m{}.{} {length:?} for a {gate:?} Gate",
                        key.0, key.1
                    ));
                }
            }
        }
        assert!(
            ended_one_shots > 0,
            "seed {seed}: no One-Shot MIDI note on the wire"
        );
        assert!(
            long.is_empty(),
            "seed {seed}: One-Shot MIDI notes longer on the wire than their Gate: {long:?}"
        );
    }
}
