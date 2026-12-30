//! Plays what a step, a press or a drain hands over on the instruments: every release of a key
//! before its presses, then one press per key or sound. Shape gets no layer to ask here.

use super::held_keys::{HeldKeys, KeyEvent, KeyPress, Sound};
use super::key_sound::{lets_up, plays_pads};
use super::modulation::RoutedMusicalEvents;
use super::note_gate::{holds_keys, land_press};
use super::slot_bend::SlotBends;
use super::slot_control::ControlValue;
use super::NativeInstrumentSlot;
use crate::protocol::PadHit;

/// Plays `events`, whose keys have landed, through the held keys and the slots' bends into their
/// output lanes, every release of a key before its presses, after merging the tick's duplicates.
pub(super) fn play_keys(
    (held_keys, slot_bends): (&mut HeldKeys, &mut SlotBends),
    instruments: &[NativeInstrumentSlot],
    bpm: f64,
    events: &mut RoutedMusicalEvents,
) {
    releases_before_presses(&mut events.keys);
    dedupe_note_ons(events, instruments);
    let land = |press: &_| land_press(press, instruments, bpm);
    let lets_up = |release: &_, held| lets_up(instruments, release, held);
    let mut keys = std::mem::take(&mut events.keys).into_iter().peekable();
    while keys.peek().is_some() {
        let run = std::iter::from_fn(|| keys.next_if(|key| !key.is_control()));
        held_keys.play(run, land, lets_up, events);
        let Some(KeyEvent::Control(control)) = keys.next() else {
            continue;
        };
        let Some(place) = control.place(instruments) else {
            continue;
        };
        if let ControlValue::Bend(share) = control.value {
            slot_bends.play_lane_bend(instruments, usize::from(control.slot), share, events);
        } else {
            control.send_filter(place, events);
        }
    }
}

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
            KeyEvent::Release(..) | KeyEvent::ReleaseTurns(_) | KeyEvent::ReleaseAll { .. } => {}
            KeyEvent::Press(..) | KeyEvent::Control(..) => continue,
        }
        let first_press = keys[tick_start..index].iter().position(
            |earlier| matches!(earlier, KeyEvent::Press(press, Some(sound)) if releases(&keys[index], press, sound)),
        );
        if let Some(first) = first_press {
            let start = lane_values_start(keys, KeyEvent::is_control, tick_start + first);
            keys[start..=index].rotate_right(1);
        }
    }
}

fn releases(event: &KeyEvent, press: &KeyPress, sound: &Sound) -> bool {
    match event {
        KeyEvent::Release(release, voice) => {
            (release.slot, release.note) == (press.slot, press.note)
                && voice.is_none_or(|voice| sound.pad_voice() == Some(voice))
        }
        KeyEvent::ReleaseTurns(release) => {
            (release.slot, release.note, release.pad) == (press.slot, press.note, press.pad)
        }
        KeyEvent::ReleaseAll { slots, drain, .. } => {
            slots & (1 << press.slot) != 0 && !drain.leaves(press.player)
        }
        KeyEvent::Press(..) | KeyEvent::Control(..) | KeyEvent::NextTick => false,
    }
}

/// The presses that sound together on one tick play one hit per key, or per sound, whatever
/// layer, event kind or Delay produced them: the loudest, or the first of the loudest, whole and
/// in its place; each other press leaves with its tile's lane values.
/// Presses on either side of a release or a step boundary keep both. Hits of one Sampler or Drum
/// pad merge when they come out as one sound at one pitch, on a Drum only those of one player; so do
/// presses of one held key of a Sampler, its note on one sample, which would cut each other.
pub(super) fn dedupe_note_ons(
    routed: &mut RoutedMusicalEvents,
    instruments: &[NativeInstrumentSlot],
) {
    let keys = &mut routed.keys;
    let mut index = 0;
    while index < keys.len() {
        let KeyEvent::Press(press, Some(sound)) = &keys[index] else {
            index += 1;
            continue;
        };
        let earlier = keys[..index].iter().rposition(|event| match event {
            KeyEvent::Press(other, Some(heard)) => {
                merges((other, heard), (press, sound), instruments)
            }
            KeyEvent::NextTick => true,
            release => releases(release, press, sound),
        });
        match earlier {
            Some(first) if matches!(&keys[first], KeyEvent::Press(other, Some(heard)) if merges((other, heard), (press, sound), instruments)) =>
            {
                let KeyEvent::Press(_, Some(kept)) = &keys[first] else {
                    unreachable!("checked a press");
                };
                let loser = if sound.velocity() > kept.velocity() {
                    first
                } else {
                    index
                };
                let start = lane_values_start(keys, KeyEvent::is_control, loser);
                keys.drain(start..=loser);
                index = if loser == index {
                    start
                } else {
                    index - (loser + 1 - start) + 1
                };
            }
            _ => index += 1,
        }
    }
}

/// Where the lane values a tile sent for the press at `index` start: the controls right
/// before it.
fn lane_values_start<E>(keys: &[E], is_control: impl Fn(&E) -> bool, index: usize) -> usize {
    keys[..index]
        .iter()
        .rposition(|event| !is_control(event))
        .map_or(0, |earlier| earlier + 1)
}

/// Removes the presses `drops` picks from `keys`, a layer's own or what it handed over, each with
/// its tile's lane values, which `is_control` tells.
pub(super) fn drop_presses<E>(
    keys: &mut Vec<E>,
    is_control: impl Fn(&E) -> bool,
    drops: impl Fn(&E) -> bool,
) {
    let mut index = keys.len();
    while index > 0 {
        index -= 1;
        if drops(&keys[index]) {
            let start = lane_values_start(keys, &is_control, index);
            keys.drain(start..=index);
            index = start;
        }
    }
}

fn merges(
    (first, first_sound): (&KeyPress, &Sound),
    (next, next_sound): (&KeyPress, &Sound),
    instruments: &[NativeInstrumentSlot],
) -> bool {
    match (first_sound, next_sound) {
        (Sound::Sample(a), Sound::Sample(b)) => {
            let held = |press: &KeyPress| {
                press.length_ms.is_none()
                    && (instruments.get(usize::from(press.slot))).is_some_and(holds_keys)
            };
            let one_key = held(first) && held(next) && first.note == next.note;
            one_sound(a, b) && (a.pad == b.pad || one_key)
        }
        (Sound::Drum(a), Sound::Drum(b)) => {
            first.player == next.player && a.pad == b.pad && one_sound(a, b)
        }
        (a, b) => {
            let one_key = (first.slot, first.note) == (next.slot, next.note);
            one_key && !plays_pads(instruments, first.slot) || a.same_voice(b)
        }
    }
}

fn one_sound(a: &PadHit, b: &PadHit) -> bool {
    let sound = |hit: &PadHit| (hit.instrument_slot, hit.voice, hit.pitch_cents);
    sound(a) == sound(b)
}
