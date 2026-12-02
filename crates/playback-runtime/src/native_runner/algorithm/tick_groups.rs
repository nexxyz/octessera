//! How a pulse step's layer ticks reach the output: each at its offset after the pulse's stamp,
//! in time order; at one offset in the order of the rounds its step times played them in, and
//! within a round by phase: what landed before its step time, the drains the due layers take, then the
//! steps with what lands at their step time. What every layer plays at one offset, round and
//! phase is one tick, so its releases go before its presses whichever layer played them.

use crate::native_runner::held_keys::KeyEvent;
use crate::native_runner::modulation::RoutedMusicalEvents;

/// Where a tick plays among what its round plays at one offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::native_runner) enum TickPhase {
    /// What a Delay queue lands before the round's step time.
    Landed,
    /// The drains the layers due at the step time land before any of them steps.
    Drain,
    /// The steps, with what lands at their step time.
    Step,
}

/// What one layer plays at an offset after the pulse's stamp, in a round and a phase: a round is
/// twice the position of the step time it plays at among those the pulse holds, or,
/// landed between two of them, one more than twice its own place.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::native_runner) struct LayerTick {
    pub(in crate::native_runner) offset: u64,
    pub(in crate::native_runner) round: u64,
    pub(in crate::native_runner) phase: TickPhase,
    pub(in crate::native_runner) events: RoutedMusicalEvents,
}

/// The rounds what a Delay queue lands takes among a pulse step's step times.
#[derive(Clone, Copy, Debug)]
pub(in crate::native_runner) enum LandingRounds {
    /// On an external clock, before a step time, in its round.
    Before(u64),
    /// On an external clock, with the step at the last step time the pulse played, in its round.
    With(u64),
    /// On the internal clock, between two rounds, each place in its own round, and one at the
    /// earlier round's step time with its step.
    Between { after: Option<u64>, before: u64 },
}

impl LandingRounds {
    /// The round and phase what lands at queue position `place` plays in.
    pub(in crate::native_runner) fn of(self, place: u64) -> (u64, TickPhase) {
        match self {
            Self::Before(round) => (round, TickPhase::Landed),
            Self::With(round) => (round, TickPhase::Step),
            Self::Between { after, before } => {
                let own = 2 * place;
                if after == Some(own) {
                    return (own, TickPhase::Step);
                }
                let first = after.map_or(0, |after| after + 1);
                let round = (own + 1).max(first).min(before.saturating_sub(1));
                (round, TickPhase::Landed)
            }
        }
    }
}

/// A tick on its way out, with its layer and its place among the layer's ticks.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::native_runner) struct OrderedTick {
    layer: usize,
    place: usize,
    tick: LayerTick,
}

/// Moves every layer's ticks, through `order`, into `now`, what plays at the pulse's stamp, and
/// `later`, a group per offset after it in time order.
pub(super) fn group_layer_ticks(
    layer_ticks: &mut [Vec<LayerTick>],
    order: &mut Vec<OrderedTick>,
    now: &mut RoutedMusicalEvents,
    later: &mut Vec<(u64, RoutedMusicalEvents)>,
) {
    for (layer, ticks) in layer_ticks.iter_mut().enumerate() {
        let filled = ticks.drain(..).filter(|tick| !tick.events.is_empty());
        order.extend(
            filled
                .enumerate()
                .map(|(place, tick)| OrderedTick { layer, place, tick }),
        );
    }
    order.sort_unstable_by_key(|ordered| {
        let tick = &ordered.tick;
        (
            tick.offset,
            tick.round,
            tick.phase,
            ordered.layer,
            ordered.place,
        )
    });
    let mut last = None;
    for ordered in order.drain(..) {
        let LayerTick {
            offset,
            round,
            phase,
            mut events,
        } = ordered.tick;
        if last.is_some_and(|(at, last_tick)| at == offset && last_tick != (round, phase)) {
            events.keys.insert(0, KeyEvent::NextTick);
        }
        if offset == 0 {
            now.extend(events);
        } else {
            match later.last_mut() {
                Some((at, group)) if *at == offset => group.extend(events),
                _ => later.push((offset, events)),
            }
        }
        last = Some((offset, (round, phase)));
    }
}

#[cfg(test)]
mod tests {
    use super::{group_layer_ticks, LayerTick, TickPhase};
    use crate::native_runner::held_keys::{KeyEvent, KeyPress, Sound};
    use crate::native_runner::modulation::RoutedMusicalEvents;

    fn tick(phase: TickPhase, key: KeyEvent) -> LayerTick {
        LayerTick {
            offset: 5,
            round: 4,
            phase,
            events: RoutedMusicalEvents {
                keys: vec![key],
                ..RoutedMusicalEvents::default()
            },
        }
    }

    /// Layer 1 lands a press of a key before a step time and layer 0's step at that time releases
    /// it, at one offset and round: the landed press goes first, in a tick of its own, so the
    /// release ends it instead of going before it as a release within one tick does.
    #[test]
    fn a_landed_press_plays_a_tick_before_a_step_release_of_its_key_at_one_offset_and_round() {
        let press = KeyEvent::Press(KeyPress {
            slot: 0,
            pitch: 60,
            sound: Sound::Audio {
                channel: 0,
                note: 60,
                velocity: 100,
            },
            length_ms: None,
            holds: true,
            cuts: true,
            lane_source: None,
            origin: None,
            arp_gap: None,
            layer: None,
            live: false,
        });
        let release = KeyEvent::release(0, 60, None);
        let mut layer_ticks = [
            vec![tick(TickPhase::Step, release.clone())],
            vec![tick(TickPhase::Landed, press.clone())],
        ];
        let (mut now, mut later) = (RoutedMusicalEvents::default(), Vec::new());
        group_layer_ticks(&mut layer_ticks, &mut Vec::new(), &mut now, &mut later);
        assert!(now.is_empty(), "{now:?}");
        let keys = later.iter().map(|(at, events)| (*at, events.keys.clone()));
        let expected = (5, vec![press, KeyEvent::NextTick, release]);
        assert_eq!(keys.collect::<Vec<_>>(), vec![expected]);
    }
}
