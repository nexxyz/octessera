//! The order and merge of what one layer step sends the held keys: every release of a key
//! before its presses, then one press per key or sound.

use super::held_keys::{KeyEvent, KeyPress, Sound};
use super::modulation::RoutedMusicalEvents;
use super::{InstrumentType, NativeInstrumentSlot};

/// Within a tick every release of a key plays before any press of it, whatever layer, source or
/// Delay produced them, so a key that goes dark on one tile as it lights on another sounds; the
/// press keeps its tile's lane values right before it.
pub(super) fn releases_before_presses(keys: &mut [KeyEvent]) {
    let mut tick_start = 0;
    for index in 0..keys.len() {
        match keys[index] {
            KeyEvent::NextTick => {
                tick_start = index + 1;
                continue;
            }
            KeyEvent::Release { .. } | KeyEvent::ReleaseAll { .. } => {}
            KeyEvent::Press(_) | KeyEvent::Control { .. } | KeyEvent::LaneBend { .. } => continue,
        }
        let first_press = keys[tick_start..index].iter().position(
            |earlier| matches!(earlier, KeyEvent::Press(press) if releases(&keys[index], press)),
        );
        if let Some(first) = first_press {
            let start = lane_values_start(keys, tick_start + first);
            keys[start..=index].rotate_right(1);
        }
    }
}

fn releases(event: &KeyEvent, press: &KeyPress) -> bool {
    match event {
        KeyEvent::Release {
            slot, pitch, pad, ..
        } => {
            (*slot, *pitch) == (press.slot, press.pitch)
                && pad.is_none_or(|pad| press.sound.pad() == Some(pad))
        }
        KeyEvent::ReleaseAll {
            slots,
            spares_keyboard,
        } => slots & (1 << press.slot) != 0 && !(*spares_keyboard && press.keyboard.is_some()),
        KeyEvent::Press(_)
        | KeyEvent::Control { .. }
        | KeyEvent::LaneBend { .. }
        | KeyEvent::NextTick => false,
    }
}

/// The presses that sound together on one tick play one hit per key, or per sound, whatever
/// layer, event kind or Delay produced them: the loudest, or the first of the loudest, whole,
/// with its tile's lane values in the first one's place. The lane values of a press that loses
/// stay for an Arp Octaves copy of its tile right after it, which has none of its own.
/// Presses on either side of a release or a step boundary keep both. On a Sampler, tiles stamped
/// with the same sample and pitch merge; Drum hits never do.
pub(super) fn dedupe_note_ons(
    routed: &mut RoutedMusicalEvents,
    instruments: &[NativeInstrumentSlot],
) {
    let keys = &mut routed.keys;
    let mut index = 0;
    while index < keys.len() {
        let KeyEvent::Press(press) = &keys[index] else {
            index += 1;
            continue;
        };
        let earlier = keys[..index].iter().rposition(|event| match event {
            KeyEvent::Press(other) => merges(other, press, instruments),
            KeyEvent::NextTick => true,
            release => releases(release, press),
        });
        match earlier {
            Some(first) if matches!(&keys[first], KeyEvent::Press(other) if merges(other, press, instruments)) =>
            {
                let start = lane_values_start(keys, index);
                let mut values: Vec<_> = keys.drain(start..=index).collect();
                let Some(KeyEvent::Press(later)) = values.pop() else {
                    unreachable!("checked a press");
                };
                index = start;
                let KeyEvent::Press(kept) = &keys[first] else {
                    unreachable!("checked a press");
                };
                if later.sound.velocity() > kept.sound.velocity() {
                    let first_start = lane_values_start(keys, first);
                    index = index + values.len() - (first - first_start);
                    keys[first] = KeyEvent::Press(later);
                    keys.splice(first_start..first, values);
                } else if matches!(keys.get(start), Some(KeyEvent::Press(next))
                    if later.lane_source.is_some() && (next.slot, &next.lane_source) == (later.slot, &later.lane_source))
                {
                    keys.splice(start..start, values);
                }
            }
            _ => index += 1,
        }
    }
}

/// Where the lane values a tile sent for the press at `index` start: the CCs and bend of its
/// X/Y lanes right before it.
fn lane_values_start(keys: &[KeyEvent], index: usize) -> usize {
    keys[..index]
        .iter()
        .rposition(|event| {
            !matches!(
                event,
                KeyEvent::LaneBend { .. } | KeyEvent::Control { lane: true, .. }
            )
        })
        .map_or(0, |earlier| earlier + 1)
}

/// Removes the presses `drops` picks from `keys`, each with its tile's lane values.
pub(super) fn drop_presses(keys: &mut Vec<KeyEvent>, drops: impl Fn(&KeyEvent) -> bool) {
    let mut index = keys.len();
    while index > 0 {
        index -= 1;
        if drops(&keys[index]) {
            let start = lane_values_start(keys, index);
            keys.drain(start..=index);
            index = start;
        }
    }
}

fn merges(first: &KeyPress, next: &KeyPress, instruments: &[NativeInstrumentSlot]) -> bool {
    match (&first.sound, &next.sound) {
        (Sound::Sample(a), Sound::Sample(b)) => {
            instruments
                .get(usize::from(a.instrument_slot))
                .is_some_and(|instrument| instrument.kind == InstrumentType::Sampler)
                && (a.instrument_slot, a.voice, a.pitch_cents)
                    == (b.instrument_slot, b.voice, b.pitch_cents)
        }
        (Sound::Drum(_), _)
        | (_, Sound::Drum(_))
        | (Sound::Sample(_), _)
        | (_, Sound::Sample(_)) => false,
        (a, b) => (first.slot, first.pitch) == (next.slot, next.pitch) || a.same_voice(b),
    }
}
