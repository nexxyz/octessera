//! The script's clock reads: how many pulses each carries, when its external clocks arrive, and
//! when the sinks hear what they play.

use super::super::*;
use super::changes::{free_scan, full_intensity, set_x_binding, CHANGED};
use super::menu_edits::{menu_number, menu_pick, menu_pick_value, place_layer};
use super::setup::PLAIN;
use super::{sinks, Pace, Run, CHECK_PULSES, STEP, TILES};
use crate::protocol::ClockArrival;

impl Run {
    /// One pulse.
    pub(super) fn pulse(&mut self, at: &str) {
        self.clock_read(at, 1);
    }

    /// The next of `left` pulses still to play this step: one, or now and then a read of
    /// several at once, up to two steps of 1/16, as a late catch-up on the internal clock or a
    /// batched read of an external one brings them. A read stays under a beat, past which it
    /// would strike nothing by design, but on the stalling run, whose step before a stall's
    /// starts with it. Returns how many it played.
    pub(super) fn step_pulses(&mut self, at: &str, left: u32) -> u32 {
        let pulses = if left == STEP && self.stalls_at(self.step) {
            self.stall_pulses(self.step)
        } else if self.reads.chance(10) {
            (2 + self.reads.below(11) as u32).min(left)
        } else {
            1
        };
        self.clock_read(at, pulses);
        pulses
    }

    /// Whether the stalling run's step `step` starts with a long read: five steps a seed.
    pub(super) fn stalls_at(&self, step: usize) -> bool {
        self.pace == Pace::Stalling && step % 32 == 7
    }

    /// How long a read the stall at `step` is: alternately a stall of 26 to 40 pulses, whose
    /// presses but the last pulse's strike nothing, and a catch-up of 13 to 24, which strikes
    /// every pulse's, its first clock on an external one still within a beat.
    fn stall_pulses(&mut self, step: usize) -> u32 {
        if (step / 32).is_multiple_of(2) {
            26 + self.reads.below(15) as u32
        } else {
            13 + self.reads.below(12) as u32
        }
    }

    /// Before a stall, while playing: a swing of its own, the MIDI Inst. One-Shot with layer 2
    /// on it, striking on note-on at once, and a tile of layer 2 pressed, which strikes at its
    /// next step of 1/16, inside the long read, so Gates meet the read on the wire, and a keyboard key
    /// down on a layer's Live Inst. that stays down through it.
    pub(super) fn before_stall(&mut self, step: usize) {
        let at = format!("{step}*");
        self.check_keys(&at, true);
        if self.runner.transport.transport != RuntimeTransportState::Playing {
            self.input(&at, json!({ "type": "button_s", "pressed": true }));
        }
        for key in ["transport.swingA", "transport.swingB"] {
            let swing = 1 + self.rng.below(7) as i32;
            menu_number(&mut self.runner, key, swing);
        }
        let runner = &mut self.runner;
        menu_pick_value(runner, "instruments.4.type", "midi");
        menu_pick_value(runner, "instruments.4.noteBehavior", "oneshot");
        if runner.instrument_muted(4) {
            runner.toggle_instrument_mute(4);
        }
        if runner.layers[1].engine.behavior() != NativeBehavior::Keys {
            runner.catch_up_menu();
            runner.select_layer_behavior(1, "keys").unwrap();
        }
        for slot in 0..2 {
            set_x_binding(runner, 1, slot, None);
        }
        place_layer(runner, 1, 5);
        menu_pick(runner, "layers.1.link.mapping.activate.action", 1);
        full_intensity(runner, 1);
        for stamp in 0..4 {
            menu_pick_value(
                runner,
                &format!("layers.1.link.delayStamps.{stamp}.delay"),
                "0",
            );
        }
        // A step of 1/16 stays under the shortest catch-up, 13 pulses, however far swing moves it.
        menu_pick_value(runner, "layers.1.algorithmStep", "1/16");
        free_scan(runner, 1);
        for (field, value) in [
            ("link.triggerProbabilityMode", "full"),
            ("link.scanMode", "none"),
            ("link.arp.mode", "none"),
            ("build.keys.quantize", "step"),
        ] {
            menu_pick_value(runner, &format!("layers.1.{field}"), value);
        }
        // A dark tile that plays a note: a note stamp may leave some silent, and a Stamp mode
        // with nothing stamped all of them, so then the layer maps by scale.
        let fit = |run: &Run| {
            run.forget_pitches();
            (0..TILES).find(|index| !run.lit[1][*index] && run.pitch_of(1, *index).is_some())
        };
        if fit(self).is_none() {
            menu_pick_value(&mut self.runner, "layers.1.link.pitch.mode", "scale");
        }
        let messages = self.runner.messages_without_snapshot().unwrap();
        self.hear(&at, &messages);
        if let Some(index) = fit(self) {
            self.set_tile(&at, 1, index, true, step);
        }
        let channel = CHANGED[self.rng.below(CHANGED.len() as u64) as usize] as u8;
        let note = 48 + self.rng.below(24) as u8;
        self.notes_in(&at, channel, note, 100);
    }

    /// `pulses` pulses, in one read, or one read each on the run that plays every pulse alone.
    /// Their external clocks arrive a pulse of the master tempo apart in both, the first up to
    /// 4 ms before it is due, as a host stamps each clock it receives, so the measured tempo
    /// moves.
    fn clock_read(&mut self, at: &str, pulses: u32) {
        let early = std::time::Duration::from_micros(self.reads.below(4001));
        let first = self.clock + self.pulse - early;
        if self.pace != Pace::OneByOne {
            self.read(at, pulses, first);
        } else {
            for clock in 0..pulses {
                self.read(at, 1, first + self.pulse * clock);
            }
        }
    }

    /// `pulses` pulses in one message, its first clock arrived at `first`, with the held keys
    /// checked at every step of 1/16 and the plain layer at each of its own steps. A message of
    /// several pulses, that plays two steps of one layer, or on an external clock steps at more
    /// than one swung step time, may end what it started, so its births go unwatched. The sinks time what it plays from its first pulse: on the internal
    /// clock where the tempo puts it, on an external one at its first clock's arrival. A stall's
    /// presses strike nothing, so after a long read no tile is settled any more.
    fn read(&mut self, at: &str, pulses: u32, first: std::time::Instant) {
        let arrival = ClockArrival {
            at: first,
            apart: self.pulse,
        };
        self.sinks.stamp = if self.external {
            (arrival.at - self.origin).as_nanos() as u64
        } else {
            self.nanos.round() as u64
        };
        let beat_pulses = crate::timing_units::BEAT_PULSES as f64;
        self.nanos += f64::from(pulses) * 60e9 / (beat_pulses * self.runner.clock_bpm());
        self.clock += self.pulse * pulses;
        let checks_before = self.pulses / CHECK_PULSES;
        self.pulses += u64::from(pulses);
        self.runner.test_set_display_time(self.clock);
        let message = if self.external {
            HostMessage::MidiRealtimeClock {
                pulses,
                arrival: Some(arrival),
            }
        } else {
            HostMessage::TransportPulseStep {
                pulses,
                source: SyncSource::Internal,
                at_ppqn_pulse: None,
                request_snapshot: Some(false),
            }
        };
        let ticks = self.runner.transport.layer_ticks.clone();
        let drains = self.runner.test_layer_drains.len();
        let shared = sinks::holders(&self.runner);
        let turns = self.arp_turn_places();
        self.runner.held_keys.trace.struck.clear();
        self.sinks.swung_from = Some(self.runner.transport.swung_ppqn_pulse);
        let playing = self.runner.transport.transport == RuntimeTransportState::Playing;
        let downbeat = self.runner.transport.awaiting_external_downbeat;
        let messages = match &mut self.wire {
            Some(wire) => wire.read(&mut self.runner, pulses, arrival, self.clock),
            None => self.runner.send(message).unwrap(),
        };
        if pulses > 12 {
            self.unsettle(true);
            if playing {
                self.long_read(at, pulses, downbeat, &messages);
            }
        }
        let transport = &self.runner.transport;
        let after = &transport.layer_ticks;
        // The swung pulse each layer that stepped once stepped at.
        let step_times = ticks
            .iter()
            .zip(after)
            .zip(&transport.layer_pulse_accumulators)
            .filter(|((before, after), _)| before != after)
            .map(|(_, rest)| transport.swung_ppqn_pulse - u64::from(*rest))
            .collect::<std::collections::BTreeSet<_>>();
        // A read of several pulses plays at once what fell due across them, so a note may start
        // and end in it, as does an external clock's pulse that swing squeezes several step
        // times into, since each step sounds at the first clock at or after its time.
        let steps_twice = pulses > 1
            || ticks
                .iter()
                .zip(after)
                .any(|(before, after)| after.saturating_sub(*before) > 1)
            || self.external && step_times.len() > 1;
        let plain_stepped = ticks.get(PLAIN) != after.get(PLAIN);
        self.watch_births(drains, shared);
        if steps_twice {
            self.sinks.watch_births = None;
        }
        self.hear_unwired(at, &messages);
        self.sinks.stamp = self.now_nanos();
        let moved = turns
            .iter()
            .zip(self.arp_turn_places())
            .filter(|(before, after)| **before != *after)
            .count();
        self.counts.arp_turns += moved;
        if self.pulses / CHECK_PULSES != checks_before {
            self.check_keys(at, false);
        }
        if plain_stepped {
            self.check_plain(self.step);
        }
    }

    /// A long read while playing: past a beat it strikes nothing before its last pulse, but on
    /// an external clock, where each clock counts from its own arrival, those of its last beat
    /// may still strike, late, and so does a Start's downbeat clock queued at its head; a
    /// catch-up strikes the One-Shot MIDI Inst. note of the tile pressed before.
    fn long_read(&mut self, at: &str, pulses: u32, downbeat: bool, messages: &[RunnerMessage]) {
        self.counts.stall_reads += 1;
        let one_shots = midi_inst_one_shots(&self.runner, messages);
        self.counts.stall_one_shots += one_shots;
        let beat_pulses = crate::timing_units::BEAT_PULSES as u32;
        if pulses > beat_pulses + 1 {
            let past = if self.external {
                self.pulse * (pulses - 1 - beat_pulses)
            } else {
                let beat = 60.0 / self.runner.clock_bpm();
                std::time::Duration::from_secs_f64(beat * f64::from(pulses - 1) / 24.0)
            };
            // The downbeat's steps go out before its status, ahead of the stalled clocks.
            let stalled = match messages
                .iter()
                .position(|message| matches!(message, RunnerMessage::RuntimeStatus { .. }))
            {
                Some(status) if downbeat => &messages[status + 1..],
                _ => messages,
            };
            let early = strikes_before(stalled, past.as_nanos() as u64 - 1000);
            if self.external {
                let last = (self.pulse * (pulses - 1)).as_nanos() as u64 - 1000;
                let late = strikes_before(stalled, last).len() - early.len();
                self.counts.external_stalls += 1;
                self.counts.last_beat_strikes += late;
            }
            assert!(
                early.is_empty(),
                "{at}: a stall of {pulses} pulses strikes {early:?} more than a beat before its                  last pulse"
            );
        } else {
            assert!(
                one_shots > 0,
                "{at}: a catch-up of {pulses} pulses strikes no One-Shot MIDI Inst. note"
            );
        }
    }

    /// Where the script's clock is, in nanoseconds since `origin`, which the sinks time the calls
    /// between clock reads at.
    fn now_nanos(&self) -> u64 {
        if self.external {
            (self.clock - self.origin).as_nanos() as u64
        } else {
            self.nanos.round() as u64
        }
    }

    /// Where each pool with keys in it plays its next turn, which each turn moves on.
    fn arp_turn_places(&self) -> Vec<Option<crate::native_runner::link_arp_clock::ArpTime>> {
        self.runner
            .link_arp
            .pools
            .iter()
            .flatten()
            .map(|pool| pool.next.filter(|_| !pool.keys.is_empty()))
            .collect()
    }
}

/// How many One-Shot notes the MIDI Inst. on slot 4 played in `messages`.
fn midi_inst_one_shots(runner: &NativeRunner, messages: &[RunnerMessage]) -> usize {
    let instrument = &runner.instruments[4];
    let Some(channel) = instrument.midi_output_channel() else {
        return 0;
    };
    if instrument.kind != InstrumentType::Midi || instrument.note_behavior != NoteBehavior::Oneshot
    {
        return 0;
    }
    messages
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::MidiEvents { events } => &events[..],
            _ => &[],
        })
        .filter(|event| {
            matches!(event, MusicalEvent::NoteOn { channel: sent, duration_ms: Some(_), .. }
                if *sent == channel)
        })
        .count()
}

/// The notes `messages` strikes before `nanos` after its stamp, as (channel, note, offset).
fn strikes_before(messages: &[RunnerMessage], nanos: u64) -> Vec<(u8, u8, u64)> {
    let mut offset = 0;
    let mut struck = Vec::new();
    for message in messages {
        match message {
            RunnerMessage::SequencedOffset { nanos } => offset = *nanos,
            RunnerMessage::MusicalEvents { events } | RunnerMessage::MidiEvents { events } => {
                for event in events {
                    if let MusicalEvent::NoteOn {
                        channel,
                        note,
                        velocity,
                        ..
                    } = *event
                    {
                        if velocity > 0 && offset < nanos {
                            struck.push((channel, note, offset));
                        }
                    }
                }
            }
            RunnerMessage::PadEvents { events } => {
                for hit in events.iter().filter_map(PadEvent::hit) {
                    if offset < nanos {
                        struck.push((hit.instrument_slot, hit.pad, offset));
                    }
                }
            }
            _ => {}
        }
    }
    struck
}
