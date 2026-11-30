//! When an Arp pool's turns fall: on the layer's warped clock while the transport plays, Synced
//! on the Speed's grid from Play or Free from the first key into an empty pool, and at the
//! patch's tempo from that key while it does not, when the host ticks the runner between
//! pulses. A pool on the other clock, as the transport starts or stops, starts on this one.

use super::link_step_span::POSITIONS_PER_PULSE;
use super::modulation::RoutedMusicalEvents;
use super::{ArpMode, ArpTiming, NativeLinkArp, NativeRunner, RuntimeTransportState};
use platform_core::LAYER_COUNT;
use std::time::Instant;

/// A time on a pool's clock: a place on the warped clock while the transport plays, an instant
/// while it does not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArpTime {
    At(u64),
    Stopped(Instant),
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

pub(super) fn is_due(next: ArpTime, now: ArpTime) -> Option<bool> {
    match (next, now) {
        (ArpTime::At(next), ArpTime::At(now)) => Some(next <= now),
        (ArpTime::Stopped(next), ArpTime::Stopped(now)) => Some(next <= now),
        _ => None,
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

    pub(super) fn arp_time(&self, now: Option<u64>) -> ArpTime {
        now.map_or_else(
            || ArpTime::Stopped(self.display.transients.now()),
            ArpTime::At,
        )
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
    /// on it from now.
    pub(super) fn start_arp_clocks(&mut self, layer_index: usize) {
        let Some(now) = self.arp_now() else {
            return;
        };
        let arp = self.layers[layer_index].link.arp;
        for pool in &mut self.link_arp.pools[layer_index] {
            if !pool.keys.is_empty() && !matches!(pool.next, Some(ArpTime::At(_))) {
                pool.next = Some(first_turn(&arp, ArpTime::At(now)));
            }
        }
    }

    /// Drops the layer's Retrig hits' keys whose presence ended by now.
    pub(super) fn close_arp_windows(&mut self, layer_index: usize) {
        if let Some(now) = self.arp_now() {
            for pool in &mut self.link_arp.pools[layer_index] {
                if !pool.keys.is_empty() {
                    pool.close_windows(ArpTime::At(now));
                }
            }
        }
    }

    /// When the next turn falls of a pool going while the transport does not play, at the
    /// internal tempo; a pool still on the warped clock is due at once.
    pub fn next_arp_deadline(&self) -> Option<Instant> {
        if self.arp_now().is_some() {
            return None;
        }
        let now = self.display.transients.now();
        (0..LAYER_COUNT)
            .filter(|layer| {
                self.layers
                    .get(*layer)
                    .is_some_and(|layer| layer.link.arp.mode != ArpMode::None)
            })
            .flat_map(|layer| &self.link_arp.pools[layer])
            .filter(|pool| !pool.keys.is_empty())
            .map(|pool| match pool.next {
                Some(ArpTime::Stopped(at)) => at,
                _ => now,
            })
            .min()
    }

    /// The turns due while the transport does not play, at the internal tempo.
    pub(super) fn play_stopped_arp_turns(&mut self) -> RoutedMusicalEvents {
        let mut out = RoutedMusicalEvents::default();
        if self.arp_now().is_some() {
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
