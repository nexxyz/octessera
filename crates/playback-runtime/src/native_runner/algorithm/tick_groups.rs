//! How a pulse step's layer ticks reach the output: each at its offset after the pulse's stamp,
//! in time order. What every layer plays at one time is one tick, so its releases go before its
//! presses whichever layer played them; a layer's own ticks at one time, such as steps caught up
//! together, stay apart in their order.

use super::LayerTicks;
use crate::native_runner::held_keys::KeyEvent;
use crate::native_runner::modulation::RoutedMusicalEvents;

/// A tick on its way out: its offset, its layer, its place among the layer's ticks, its turn
/// among the layer's ticks at that offset, and what it plays.
pub(in crate::native_runner) type OrderedTick = (u64, usize, usize, usize, RoutedMusicalEvents);

/// Moves every layer's ticks, through `order`, into `now`, what plays at the pulse's stamp, and
/// `later`, a group per offset after it in time order.
pub(super) fn group_layer_ticks(
    layer_ticks: &mut [LayerTicks],
    order: &mut Vec<OrderedTick>,
    now: &mut RoutedMusicalEvents,
    later: &mut Vec<(u64, RoutedMusicalEvents)>,
) {
    for (layer, ticks) in layer_ticks.iter_mut().enumerate() {
        let filled = ticks.drain(..).filter(|(_, events)| !events.is_empty());
        order.extend(
            filled
                .enumerate()
                .map(|(place, (offset, events))| (offset, layer, place, 0, events)),
        );
    }
    order.sort_unstable_by_key(|(offset, layer, place, ..)| (*offset, *layer, *place));
    let mut previous = None;
    let mut turn = 0;
    for (offset, layer, _, tick_turn, _) in order.iter_mut() {
        turn = if previous == Some((*offset, *layer)) {
            turn + 1
        } else {
            0
        };
        *tick_turn = turn;
        previous = Some((*offset, *layer));
    }
    order.sort_unstable_by_key(|(offset, layer, _, turn, _)| (*offset, *turn, *layer));
    let mut last = None;
    for (offset, _, _, turn, mut events) in order.drain(..) {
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
