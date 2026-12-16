//! When an Arp pool's turns fall: on the layer's warped clock while the transport plays, Synced
//! on the Speed's grid from Play or Free from the first key into an empty pool, and at the
//! patch's tempo from that key while it does not, when the host ticks the runner between
//! pulses. A pool on the other clock, as the transport starts or stops, starts on this one, and
//! one placed under another Speed or Timing plays the new one's next turn when that is sooner.
//! While an external Start waits for its first clock pulse, no turn plays.

use super::algorithm::swing::Swing;
use super::link_arp_pool::ArpPool;
use super::link_step_span::POSITIONS_PER_PULSE;
use super::modulation::RoutedMusicalEvents;
use super::{ArpMode, ArpTiming, NativeLinkArp, NativeRunner, RuntimeTransportState};
use platform_core::LAYER_COUNT;
use std::time::{Duration, Instant};

/// A time on a pool's clock: a place on the warped clock while the transport plays, an instant
/// while it does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArpTime {
    At(u64),
    Stopped(Instant),
}

/// How long one Speed from a turn at `due` lasts: on the warped clock as swing stretches or
/// squeezes it there, else at `bpm`.
pub(super) fn turn_length(arp: &NativeLinkArp, due: ArpTime, swing: Swing, bpm: f64) -> Duration {
    match due {
        ArpTime::At(due) => {
            let at = |place| swing.position_offset_nanos(place, POSITIONS_PER_PULSE, 0, bpm);
            Duration::from_nanos(at(due + arp.speed.positions()).saturating_sub(at(due)))
        }
        ArpTime::Stopped(_) => arp.speed.duration(bpm),
    }
}

/// Where the next turn of a pool woken at `at` falls: on the Speed's grid from Play when Synced,
/// at once when Free or while the transport does not play.
pub(super) fn first_turn(arp: &NativeLinkArp, at: ArpTime) -> ArpTime {
    match at {
        ArpTime::At(at) if arp.timing == ArpTiming::Synced => {
            ArpTime::At(at.div_ceil(arp.speed.positions()) * arp.speed.positions())
        }
        at => at,
    }
}

/// The turn after one due at `due` that played at `now`: a Speed later, on its grid when Synced,
/// and never at or before `now`.
pub(super) fn turn_after(arp: &NativeLinkArp, due: ArpTime, now: ArpTime, bpm: f64) -> ArpTime {
    match (due, now) {
        (ArpTime::At(due), ArpTime::At(now)) => {
            let speed = arp.speed.positions();
            let from = if arp.timing == ArpTiming::Synced {
                0
            } else {
                due % speed
            };
            ArpTime::At(((now.max(due) - from) / speed + 1) * speed + from)
        }
        (ArpTime::Stopped(due), ArpTime::Stopped(now)) => {
            let next = due + arp.speed.duration(bpm);
            ArpTime::Stopped(if next > now {
                next
            } else {
                now + arp.speed.duration(bpm)
            })
        }
        (_, now) => now,
    }
}

/// `next`, or the next turn after `now` of the Speed and Timing `arp` has now when that is sooner.
fn retimed(arp: &NativeLinkArp, next: ArpTime, now: ArpTime, bpm: f64) -> ArpTime {
    match (next, now) {
        (ArpTime::At(next), ArpTime::At(now)) => {
            let speed = arp.speed.positions();
            let after = match arp.timing {
                ArpTiming::Synced => (now / speed + 1) * speed,
                ArpTiming::Free => now + speed,
            };
            ArpTime::At(next.min(after))
        }
        (ArpTime::Stopped(next), ArpTime::Stopped(now)) => {
            ArpTime::Stopped(next.min(now + arp.speed.duration(bpm)))
        }
        (next, _) => next,
    }
}

pub(super) fn is_due(next: ArpTime, now: ArpTime) -> Option<bool> {
    match (next, now) {
        (ArpTime::At(next), ArpTime::At(now)) => Some(next <= now),
        (ArpTime::Stopped(next), ArpTime::Stopped(now)) => Some(next <= now),
        _ => None,
    }
}

impl ArpPool {
    /// Places the pool's next turn at `next`, under `arp`'s Speed and Timing.
    pub(super) fn clock(&mut self, arp: &NativeLinkArp, next: ArpTime) {
        self.next = Some(next);
        self.clocked = Some((arp.speed, arp.timing));
    }

    /// The pool's next turn after `arp`'s Speed or Timing changed since it was placed.
    pub(super) fn retime(&mut self, arp: &NativeLinkArp, now: ArpTime, bpm: f64) {
        if let Some(next) = self.next {
            if self.clocked != Some((arp.speed, arp.timing)) {
                self.clock(arp, retimed(arp, next, now, bpm));
            }
        }
    }
}

impl NativeRunner {
    /// Now on the warped clock, in queue positions, while the transport plays; None while it does
    /// not, or waits for an external clock's first pulse.
    pub(super) fn arp_now(&self) -> Option<u64> {
        (self.transport.transport == RuntimeTransportState::Playing
            && !self.transport.awaiting_external_downbeat)
            .then(|| self.transport.swung_ppqn_pulse * POSITIONS_PER_PULSE)
    }

    /// The Arp's time for something that lands `now` (None off the warped clock): an instant
    /// while the transport does not play; None while an external Start waits for its first
    /// pulse, when no turn plays.
    pub(super) fn arp_time(&self, now: Option<u64>) -> Option<ArpTime> {
        match now {
            Some(now) => Some(ArpTime::At(now)),
            None if self.transport.transport == RuntimeTransportState::Playing => None,
            None => Some(ArpTime::Stopped(self.display.transients.now())),
        }
    }

    /// The tempo a turn at `now` plays at: the clock's while the transport plays, the patch's
    /// while it does not.
    pub(super) fn arp_bpm(&self, now: ArpTime) -> f64 {
        match now {
            ArpTime::At(_) => self.clock_bpm(),
            ArpTime::Stopped(_) => self.transport.bpm,
        }
    }

    /// The places the layer's pools play their next turns at, on the warped clock.
    pub(super) fn waiting_arp_turns(&self, layer_index: usize) -> impl Iterator<Item = u64> + '_ {
        let on = self
            .layers
            .get(layer_index)
            .is_some_and(|layer| layer.link.arp.mode != ArpMode::None);
        self.link_arp.pools[layer_index]
            .iter()
            .filter(move |pool| on && !pool.keys.is_empty())
            .filter_map(|pool| match pool.next {
                Some(ArpTime::At(at)) => Some(at),
                _ => None,
            })
    }

    /// Puts the layer's pools whose clock is not the warped one, as after the transport started,
    /// on it from now, and retimes those placed under another Speed or Timing.
    pub(super) fn start_arp_clocks(&mut self, layer_index: usize) {
        let Some(now) = self.arp_now() else {
            return;
        };
        let arp = self.layers[layer_index].link.arp;
        let bpm = self.clock_bpm();
        for pool in &mut self.link_arp.pools[layer_index] {
            if pool.keys.is_empty() {
                continue;
            }
            if matches!(pool.next, Some(ArpTime::At(_))) {
                pool.retime(&arp, ArpTime::At(now), bpm);
            } else {
                pool.clock(&arp, first_turn(&arp, ArpTime::At(now)));
            }
        }
    }

    /// At Resume, converts each paused pool's remaining time back to positions on the warped
    /// clock, the inverse of `keep_arp_keys`; Synced then takes its grid's next step.
    pub(super) fn resume_arp_clocks(&mut self) {
        let Some(place) = self.arp_now() else {
            return;
        };
        let now = self.display.transients.now();
        let bpm = self.transport.bpm;
        for (layer, pools) in self.link_arp.pools.iter_mut().enumerate() {
            let arp = self.layers[layer].link.arp;
            for pool in pools.iter_mut() {
                if let Some(ArpTime::Stopped(next)) = pool.next {
                    let turns = next.saturating_duration_since(now).as_secs_f64()
                        / arp.speed.duration(bpm).as_secs_f64();
                    let ahead = (turns * arp.speed.positions() as f64).round() as u64;
                    pool.next = Some(first_turn(&arp, ArpTime::At(place + ahead)));
                }
            }
        }
    }

    /// After the patch's tempo went from `from_bpm` to `to_bpm`, plays the rest of each turn
    /// waiting while the transport does not play at the new tempo, as a turn on the warped clock
    /// plays the rest of its Speed at it.
    pub(super) fn retime_stopped_arp_turns(&mut self, from_bpm: f64, to_bpm: f64) {
        let now = self.display.transients.now();
        for pool in self.link_arp.pools.iter_mut().flatten() {
            if let Some(ArpTime::Stopped(next)) = pool.next {
                let rest = next
                    .saturating_duration_since(now)
                    .mul_f64(from_bpm / to_bpm);
                pool.next = Some(ArpTime::Stopped(now + rest));
            }
        }
    }

    /// Takes the layer's Retrig hits' keys whose presence ended by now out of their pools.
    pub(super) fn close_arp_windows(&mut self, layer_index: usize) {
        let Some(now) = self.arp_now() else {
            return;
        };
        let closing = self.link_arp.pools[layer_index].iter().any(|pool| {
            pool.keys
                .iter()
                .any(|key| key.until.is_some_and(|until| until <= now))
        });
        if !closing {
            return;
        }
        let arp = self.layers[layer_index].link.arp;
        let struck = self.struck_keys();
        for pool in &mut self.link_arp.pools[layer_index] {
            pool.close_windows(ArpTime::At(now), &arp, struck);
        }
    }

    /// When the next turn falls of a pool going while the transport does not play, at the
    /// patch's tempo; a pool still on the warped clock is due at once.
    pub fn next_arp_deadline(&self) -> Option<Instant> {
        if self.transport.transport == RuntimeTransportState::Playing {
            return None;
        }
        let now = self.display.transients.now();
        let bpm = self.transport.bpm;
        (0..LAYER_COUNT)
            .filter_map(|layer| {
                let arp = self.layers.get(layer)?.link.arp;
                (arp.mode != ArpMode::None).then_some((layer, arp))
            })
            .flat_map(|(layer, arp)| {
                self.link_arp.pools[layer]
                    .iter()
                    .map(move |pool| (pool, arp))
            })
            .filter(|(pool, _)| !pool.keys.is_empty())
            .map(|(pool, arp)| match pool.next {
                Some(ArpTime::Stopped(at)) if pool.clocked == Some((arp.speed, arp.timing)) => at,
                Some(ArpTime::Stopped(at)) => at.min(now + arp.speed.duration(bpm)),
                _ => now,
            })
            .min()
    }

    /// The turns due while the transport does not play, at the patch's tempo.
    pub(super) fn play_stopped_arp_turns(&mut self) -> RoutedMusicalEvents {
        let mut out = RoutedMusicalEvents::default();
        if self.transport.transport == RuntimeTransportState::Playing {
            return out;
        }
        for layer in 0..LAYER_COUNT {
            if self.link_arp.pools[layer]
                .iter()
                .any(|pool| !pool.keys.is_empty())
            {
                out.extend(self.play_through_arp(layer, RoutedMusicalEvents::default(), None));
            }
        }
        out
    }
}
