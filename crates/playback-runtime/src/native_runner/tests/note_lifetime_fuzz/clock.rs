//! The script's clock reads: how many pulses each carries, when its external clocks arrive, and
//! when the sinks hear what they play.

use super::super::*;
use super::setup::PLAIN;
use super::{sinks, Run, CHECK_PULSES};
use crate::protocol::ClockArrival;

/// A pulse at 120 BPM, which the script's clock moves on by.
const PULSE: std::time::Duration = std::time::Duration::from_micros(20_833);

impl Run {
    /// One pulse.
    pub(super) fn pulse(&mut self, at: &str) {
        self.clock_read(at, 1);
    }

    /// The next of `left` pulses still to play this step: one, or now and then a read of
    /// several at once, up to two steps of 1/16, as a late catch-up on the internal clock or a
    /// batched read of an external one brings them. A read stays under a beat, past which it
    /// would strike nothing by design. Returns how many it played.
    pub(super) fn step_pulses(&mut self, at: &str, left: u32) -> u32 {
        let pulses = if self.reads.chance(10) {
            (2 + self.reads.below(11) as u32).min(left)
        } else {
            1
        };
        self.clock_read(at, pulses);
        pulses
    }

    /// `pulses` pulses, in one read, or one read each on the run that plays every pulse alone.
    /// Their external clocks arrive a pulse apart in both, the first up to 4 ms before it is
    /// due, as a host stamps each clock it receives, so the measured tempo moves.
    fn clock_read(&mut self, at: &str, pulses: u32) {
        let early = std::time::Duration::from_micros(self.reads.below(4001));
        let first = self.clock + PULSE - early;
        if self.batches {
            self.read(at, pulses, first);
        } else {
            for clock in 0..pulses {
                self.read(at, 1, first + PULSE * clock);
            }
        }
    }

    /// `pulses` pulses in one message, its first clock arrived at `first`, with the held keys
    /// checked at every step of 1/16 and the plain layer at each of its own steps. A message of
    /// several pulses, or that plays two steps of one layer, may end what it started, so its
    /// births go unwatched. The sinks time what it plays from its first pulse: on the internal
    /// clock where the tempo puts it, on an external one at its first clock's arrival.
    fn read(&mut self, at: &str, pulses: u32, first: std::time::Instant) {
        let arrival = ClockArrival {
            at: first,
            apart: PULSE,
        };
        self.sinks.stamp = if self.external {
            (arrival.at - self.origin).as_nanos() as u64
        } else {
            self.nanos.round() as u64
        };
        let beat_pulses = crate::timing_units::BEAT_PULSES as f64;
        self.nanos += f64::from(pulses) * 60e9 / (beat_pulses * self.runner.clock_bpm());
        self.clock += PULSE * pulses;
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
        let messages = self.runner.send(message).unwrap();
        let after = &self.runner.transport.layer_ticks;
        // A read of several pulses plays at once what fell due across them, so a note may start
        // and end in it.
        let steps_twice = pulses > 1
            || ticks
                .iter()
                .zip(after)
                .any(|(before, after)| after.saturating_sub(*before) > 1);
        let plain_stepped = ticks.get(PLAIN) != after.get(PLAIN);
        self.watch_births(drains, shared);
        if steps_twice {
            self.sinks.watch_births = None;
        }
        self.hear(at, &messages);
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
