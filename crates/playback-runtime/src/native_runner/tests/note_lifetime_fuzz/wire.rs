//! The stall run's MIDI out: what the runner plays goes through a `PlaybackRuntime` to a host
//! whose timed sender holds each stamped message in the product's own schedule until it is due,
//! flushes it where the runtime flushes and clears it at Panic, its clock reads as the runtime's
//! own clock or an external one brings them, so what leaves the sender, and when, can be held to
//! the Gate the runner gave each note.

use super::super::*;
use super::wire_notes::{copies, cuts, gates};
use crate::protocol::ClockArrival;
use crate::runtime::{CoreRunner, RuntimeConfig};
use crate::tests::support::FakeHost;
use crate::timed_midi_sender::{midi_panic_messages, MidiSchedule};
use crate::PlaybackRuntime;
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

/// What a message is beyond its bytes: its Gate and whether it cuts.
type Tag = (Option<(u32, Instant)>, bool);

/// A message that left the sender.
#[derive(Clone)]
pub(super) struct Sent {
    pub(super) at: Instant,
    pub(super) bytes: [u8; 3],
    /// For a One-Shot note-on, the Gate the runner gave it and when the runtime was to sound it.
    pub(super) gate: Option<(u32, Instant)>,
    /// Whether the runner ended its notes in the call that sent it, or a flush or Panic did, so
    /// a note it ends may be shorter than its Gate.
    pub(super) cut: bool,
}

pub(super) struct Wire {
    runtime: PlaybackRuntime,
    host: FakeHost,
    sender: MidiSchedule,
    /// What each message waiting in the sender is, by its bytes, in the order its stamps
    /// came: when it is due, its Gate and whether it cuts.
    waiting: BTreeMap<Vec<u8>, Vec<(Instant, Tag)>>,
    pub(super) sent: Vec<Sent>,
    /// Every key a Send MIDI copy has sounded on, whose internal note-off ends that copy.
    copied: BTreeSet<(u8, u8)>,
    /// When the runtime ran, each time handing the sender the note-offs fallen due by then.
    pub(super) wakes: Vec<Instant>,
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

/// Where the host's counts and the runtime's config stood before a call.
struct Mark {
    messages: usize,
    flushes: usize,
    effects: usize,
    config: RuntimeConfig,
}

impl Wire {
    /// A runtime and host for `runner`, its MIDI out to a port, the host's clock at `origin`.
    pub(super) fn new(runner: &mut NativeRunner, origin: Instant) -> Self {
        runner.midi.output_id = Some("out-1".into());
        let runtime = PlaybackRuntime::new(RuntimeConfig {
            bpm: runner.clock_bpm(),
            sync_source: runner.transport.sync_source.clone(),
            midi_out_internal_channels: 0,
            midi_echo_guard: true,
            ..RuntimeConfig::default()
        });
        let host = FakeHost {
            clock: Some(origin),
            ..FakeHost::default()
        };
        Self {
            runtime,
            host,
            sender: MidiSchedule::default(),
            waiting: BTreeMap::new(),
            sent: Vec::new(),
            copied: BTreeSet::new(),
            wakes: Vec::new(),
        }
    }

    fn mark(&self) -> Mark {
        Mark {
            messages: self.host.midi_messages.len(),
            flushes: self.host.midi_flush_at.len(),
            effects: self.host.effects.len(),
            config: self.runtime.config().clone(),
        }
    }

    /// Hands the runtime what a call other than a clock read played.
    pub(super) fn ingest(&mut self, messages: &[RunnerMessage]) {
        let mark = self.mark();
        self.runtime
            .ingest_runner_messages(messages.to_vec(), &mut self.host)
            .unwrap();
        self.wire(mark, messages);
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
        let mark = self.mark();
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
        self.wire(mark, &messages);
        messages
    }

    /// Time passing with the internal clock stopped or paused: the runtime runs, the sender
    /// sends what falls due. Returns what the runner played.
    pub(super) fn idle(
        &mut self,
        runner: &mut NativeRunner,
        length: Duration,
    ) -> Vec<RunnerMessage> {
        let mark = self.mark();
        let mut heard = Heard {
            runner,
            messages: Vec::new(),
        };
        self.host.clock = self.host.clock.map(|clock| clock + length);
        self.runtime
            .advance_duration(length, &mut heard, &mut self.host)
            .unwrap();
        let messages = heard.messages;
        self.wire(mark, &messages);
        messages
    }

    /// A MIDI realtime byte, Stop, Start or Continue, arriving now, as a host hands the runtime
    /// its realtime bytes with their arrival. Returns what the runner played.
    pub(super) fn midi_realtime(
        &mut self,
        runner: &mut NativeRunner,
        byte: u8,
    ) -> Vec<RunnerMessage> {
        let mark = self.mark();
        let mut heard = Heard {
            runner,
            messages: Vec::new(),
        };
        let now = self.host.clock;
        self.runtime
            .handle_midi_realtime_bytes_with_output(&[byte], now, &mut heard, &mut self.host)
            .unwrap();
        let messages = heard.messages;
        self.wire(mark, &messages);
        messages
    }

    /// Whether the realtime `byte` arriving now is taken as the echo of the same message this
    /// runtime sent: one that went on the wire, or is due to, up to 250 ms ago, as the runtime's
    /// echo guard counts it.
    pub(super) fn echoes(&self, byte: u8) -> bool {
        let now = self.host.clock.unwrap();
        let window = Duration::from_millis(250);
        let due = self.waiting.get(&vec![byte]).into_iter().flatten();
        (self.sent.iter())
            .filter(|sent| sent.bytes[0] == byte)
            .map(|sent| sent.at)
            .chain(due.map(|(at, _)| *at))
            .any(|at| now <= at + window)
    }

    /// The channels an All Notes Off went out on since the `from`th message on the wire.
    pub(super) fn all_notes_off_since(&self, from: usize) -> u16 {
        self.sent[from..]
            .iter()
            .filter(|sent| sent.bytes[0] & 0xF0 == 0xB0 && sent.bytes[1] == 123)
            .fold(0, |channels, sent| channels | 1 << (sent.bytes[0] & 15))
    }

    /// The sender sends what it still holds, each at its time, as its thread would.
    pub(super) fn drain(&mut self) {
        let end = self.host.clock.unwrap() + Duration::from_secs(3600);
        self.send_due(end);
    }

    /// Takes what the host got since `mark` through the sender as its thread does: first what
    /// fell due since the last call leaves at its time; then, in order, each flush sends the
    /// waiting note-offs, keeps a note-on no waiting note-off of its note follows and drops the
    /// rest; a stamped message waits for its time (one already due leaves now, in stamp order);
    /// an untimed one leaves now, after what is due, or waits behind a waiting stamped message of
    /// its stream. A Panic clears the
    /// sender and sends its own messages. Each note-on on the wire is the runner's next note-on
    /// of its key in `messages`, a Send MIDI copy's included, in order, so a Notes Thru or Hold
    /// note-on, with no length, bounds nothing; a One-Shot's takes the length the runner gave it,
    /// which the sinks hold to the set Gate, Duration or Arp turn: an Arp turn's own length may
    /// outlast the Gate.
    fn wire(&mut self, mark: Mark, messages: &[RunnerMessage]) {
        let config = self.runtime.config().clone();
        let mut gates = gates(messages, &mark.config);
        let (keys, mut channels) = cuts(messages, &mark.config, &mut self.copied);
        // A channel Send MIDI stops copying ends the held copies on it.
        channels |= (0..16_u8)
            .filter(|channel| copies(&mark.config, *channel) && !copies(&config, *channel))
            .fold(0, |channels, channel| channels | 1 << channel);
        let now = self.host.clock.unwrap();
        self.wakes.push(now);
        self.send_due(now);
        let flushes = self.host.midi_flush_at[mark.flushes..].to_vec();
        let flushed = !flushes.is_empty();
        for index in mark.messages..=self.host.midi_messages.len() {
            for _ in flushes.iter().filter(|at| **at == index) {
                for bytes in self.sender.flush() {
                    let tag = self.take_waiting(&bytes, None);
                    self.leave(now, &bytes, tag, true);
                }
            }
            let Some(bytes) = self.host.midi_messages.get(index) else {
                break;
            };
            let mut message = [0; 3];
            for (byte, sent) in message.iter_mut().zip(bytes) {
                *byte = *sent;
            }
            let stamp = self.host.midi_message_at[index];
            let [status, data, value] = message;
            let channel = status & 15;
            let gate = (status & 0xF0 == 0x90 && value > 0)
                .then(|| {
                    let index = gates.iter().position(|(key, _)| *key == (channel, data))?;
                    let ms = gates.remove(index).1?;
                    Some((ms, stamp.unwrap_or(now)))
                })
                .flatten();
            let cut = flushed
                || channels & 1 << channel != 0
                || matches!(status & 0xF0, 0x80 | 0x90) && keys.contains(&(channel, data))
                || status & 0xF0 == 0xB0 && [120, 123].contains(&data);
            let bytes = bytes.clone();
            let waits = match stamp {
                Some(at) => Some((at, false)),
                None => {
                    self.send_due_now(now);
                    self.sender.latest_of_stream(&bytes).map(|at| (at, true))
                }
            };
            match waits {
                Some((at, untimed)) => {
                    if untimed {
                        self.sender.push_untimed(at, bytes.clone());
                    } else {
                        self.sender.push(at, bytes.clone());
                    }
                    self.waiting
                        .entry(bytes)
                        .or_default()
                        .push((at, (gate, cut)));
                }
                None => self.leave(now, &bytes, (gate, cut), false),
            }
        }
        self.send_due_now(now);
        let effects = &self.host.effects[mark.effects..];
        if effects.contains(&RuntimePlatformEffect::MidiPanic) {
            self.sender = MidiSchedule::default();
            self.waiting.clear();
            for bytes in midi_panic_messages() {
                let mut message = [0; 3];
                message[..bytes.len()].copy_from_slice(&bytes);
                self.sent.push(Sent {
                    at: now,
                    bytes: message,
                    gate: None,
                    cut: true,
                });
            }
        }
    }

    /// Sends what is due by `now`, each at its time.
    fn send_due(&mut self, now: Instant) {
        while let Some(at) = self.sender.next_due().filter(|at| *at <= now) {
            let bytes = self.sender.pop_due(now).unwrap();
            let tag = self.take_waiting(&bytes, Some(at));
            self.leave(at, &bytes, tag, false);
        }
    }

    /// Sends what is due by `now` at once, as the sender does with a stamp already passed.
    fn send_due_now(&mut self, now: Instant) {
        while let Some(at) = self.sender.next_due().filter(|at| *at <= now) {
            let bytes = self.sender.pop_due(now).unwrap();
            let tag = self.take_waiting(&bytes, Some(at));
            self.leave(now, &bytes, tag, false);
        }
    }

    /// What the sender's waiting `bytes` due `at`, or its earliest such, is.
    fn take_waiting(&mut self, bytes: &[u8], at: Option<Instant>) -> Tag {
        let waiting = self.waiting.get_mut(bytes).unwrap();
        let index = match at {
            Some(at) => waiting.iter().position(|(due, _)| *due == at).unwrap(),
            None => (0..waiting.len())
                .min_by_key(|index| waiting[*index].0)
                .unwrap(),
        };
        waiting.remove(index).1
    }

    /// Sends `bytes` at `at`; one a flush sends, `flushed`, cuts what it ends.
    fn leave(&mut self, at: Instant, bytes: &[u8], (gate, cut): Tag, flushed: bool) {
        let mut message = [0; 3];
        for (byte, sent) in message.iter_mut().zip(bytes) {
            *byte = *sent;
        }
        self.sent.push(Sent {
            at,
            bytes: message,
            gate,
            cut: cut || flushed,
        });
    }
}
