//! How a pulse step's layer ticks reach the output: each at its offset after the pulse's stamp,
//! in time order. What every layer plays at one time is one tick, so its releases go before its
//! presses whichever layer played them; a layer's own ticks at one time, such as steps caught up
//! together, stay apart in their order.

use super::LayerTicks;
use crate::native_runner::held_keys::KeyEvent;
use crate::native_runner::modulation::RoutedMusicalEvents;

/// Moves every layer's ticks into `now`, what plays at the pulse's stamp, and `later`, a group
/// per offset after it in time order.
pub(super) fn group_layer_ticks(
    layer_ticks: &mut [LayerTicks],
    now: &mut RoutedMusicalEvents,
    later: &mut Vec<(u64, RoutedMusicalEvents)>,
) {
    let mut ticks = Vec::new();
    for (layer, layer_ticks) in layer_ticks.iter_mut().enumerate() {
        for (offset, events) in layer_ticks
            .drain(..)
            .filter(|(_, events)| !events.is_empty())
        {
            let turn = ticks
                .iter()
                .filter(|(at, _, of, _)| (*at, *of) == (offset, layer))
                .count();
            ticks.push((offset, turn, layer, events));
        }
    }
    ticks.sort_by_key(|(offset, turn, layer, _)| (*offset, *turn, *layer));
    let mut last = None;
    for (offset, turn, _, mut events) in ticks {
        if last.is_some_and(|(at, last_turn)| at == offset && last_turn != turn) {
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
        last = Some((offset, turn));
    }
}
