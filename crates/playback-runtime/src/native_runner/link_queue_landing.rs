//! A layer's Delay queue landing: what falls due at a step, which waiting presses a release or
//! its tile's let-go drops, which waiting Offs a landing press drops, and how events are queued.

use super::held_keys::{KeyEvent, KeyPress};
use super::modulation::RoutedMusicalEvents;
use super::tick_keys::{ends_its_own_press, releases};
use super::{DelayedRoutedEvents, NativeRunner};
use platform_core::NoteBehavior;

impl NativeRunner {
    /// The layer's queued events due at this step.
    pub(super) fn take_due_link_entries(&mut self, layer_index: usize) -> Vec<DelayedRoutedEvents> {
        let Some(queue) = self.delayed_link_events.get_mut(layer_index) else {
            return Vec::new();
        };
        let mut due = Vec::new();
        let mut kept = Vec::new();
        for mut entry in queue.drain(..) {
            entry.remaining_steps = entry.remaining_steps.saturating_sub(1);
            if entry.remaining_steps == 0 {
                due.push(entry);
            } else {
                kept.push(entry);
            }
        }
        *queue = kept;
        for entry in &mut due {
            self.drop_muted_midi_note_ons(&mut entry.events);
        }
        due
    }

    /// What the layer's queued events due now land as at a step that plays nothing of its own,
    /// as an idle layer's step lands them.
    #[cfg(test)]
    pub(super) fn take_due_link_events(&mut self, layer_index: usize) -> RoutedMusicalEvents {
        let due = self.take_due_link_entries(layer_index);
        self.land_due_link_entries(layer_index, due, None)
    }

    /// A release drops the layer's pending held presses of its key due after it, which would
    /// otherwise start a note its release already passed; a held press is one that will hold its
    /// key when it lands.
    pub(super) fn cancel_pending_delayed_hold_note_ons_after(
        &mut self,
        layer_index: usize,
        routed: &RoutedMusicalEvents,
        note_off_due_steps: u8,
    ) {
        let released = |press: &KeyPress| {
            routed
                .keys
                .iter()
                .any(|event| ends_its_own_press(event, press))
        };
        if !routed
            .keys
            .iter()
            .any(|event| matches!(event, KeyEvent::Release { .. }))
        {
            return;
        }
        let Some(queue) = self.delayed_link_events.get_mut(layer_index) else {
            return;
        };
        let this_pass = self.link_route_calls;
        queue.retain_mut(|entry| {
            // A press queued by an earlier pass that falls due with the release is the press the
            // release ends, as when a mono lane replaces a note that has not sounded yet.
            let due = u16::from(note_off_due_steps);
            if entry.remaining_steps < due
                || (entry.remaining_steps == due && entry.queued_by == this_pass)
            {
                return true;
            }
            // Only the held presses go; a release queued with them still lands. A One-Shot press
            // stays, marked let go, should its slot hold its keys by the time it lands.
            entry
                .events
                .keys
                .retain_mut(|event| let_go_of(event, &released));
            !entry.events.is_empty()
        });
    }

    /// Presses that land, each with the routing pass that queued it, drop the layer's queued
    /// releases of their key queued no later: a tile that went dark before left them for the note
    /// a press strikes again, and they would end the new note. A press that never lands drops
    /// nothing, so the old note keeps its end, and no press drops a release whose own tile's
    /// earlier press still waits, as that press lands later and its note would have no end.
    pub(super) fn drop_releases_struck_by(
        &mut self,
        layer_index: usize,
        landed: &[(u64, KeyPress)],
    ) {
        let Some(queue) = self.delayed_link_events.get_mut(layer_index) else {
            return;
        };
        let is_release = |event: &KeyEvent| matches!(event, KeyEvent::Release { .. });
        if landed.is_empty()
            || !queue
                .iter()
                .any(|entry| entry.events.keys.iter().any(is_release))
        {
            return;
        }
        // Each waiting press as its pass, key, pad and tile, all a release needs to end it.
        let waiting = queue
            .iter()
            .flat_map(|entry| {
                entry.events.keys.iter().filter_map(|event| match event {
                    KeyEvent::Press(press) => Some((
                        entry.queued_by,
                        press.slot,
                        press.pitch,
                        press.sound.pad(),
                        press.origin,
                    )),
                    _ => None,
                })
            })
            .collect::<Vec<_>>();
        let ends_an_earlier_press = |event: &KeyEvent, queued_by: u64| {
            let KeyEvent::Release {
                slot,
                pitch,
                pad,
                origin,
            } = event
            else {
                return false;
            };
            waiting.iter().any(|(pressed_by, at, key, on, from)| {
                *pressed_by <= queued_by
                    && (at, key, from) == (slot, pitch, origin)
                    && pad.is_none_or(|pad| *on == Some(pad))
            })
        };
        queue.retain_mut(|entry| {
            let queued_by = entry.queued_by;
            entry.events.keys.retain(|event| {
                !is_release(event)
                    || ends_an_earlier_press(event, queued_by)
                    || !landed.iter().any(|(pressed_by, press)| {
                        queued_by <= *pressed_by && releases(event, press)
                    })
            });
            !entry.events.is_empty()
        });
    }

    /// Lands the queued notes due at this step: presses whose tile `released` this step go or are
    /// marked let go, a let-go press with no length never starts on a slot that holds its keys by
    /// now, and the presses left, which land, drop the releases of their key queued before them.
    pub(super) fn land_due_link_entries(
        &mut self,
        layer_index: usize,
        mut due: Vec<DelayedRoutedEvents>,
        released: Option<&RoutedMusicalEvents>,
    ) -> RoutedMusicalEvents {
        let behaviors = &self.note_behaviors;
        let mut landed = Vec::new();
        let mut events = RoutedMusicalEvents::default();
        for entry in &mut due {
            if let Some(step) = released {
                drop_due_presses_released_by(&mut entry.events, step);
            }
            entry.events.keys.retain(|event| {
                !matches!(event, KeyEvent::Press(press) if press.let_go
                    && press.length_ms.is_none()
                    && behaviors.get(usize::from(press.slot)) == Some(&NoteBehavior::Hold))
            });
            landed.extend(entry.events.keys.iter().filter_map(|event| match event {
                KeyEvent::Press(press) => Some((entry.queued_by, press.clone())),
                _ => None,
            }));
        }
        self.drop_releases_struck_by(layer_index, &landed);
        for entry in due {
            events.extend(entry.events);
        }
        events
    }
}

/// A release on the layer's step drops the held presses its own tile queued that fell due on
/// that step: the tile went dark before its delayed On sounded, so the note never starts, as
/// when the release comes a step earlier and cancels the press while it waits; a One-Shot one is
/// marked let go. Another tile's press of the same key still sounds.
fn drop_due_presses_released_by(due: &mut RoutedMusicalEvents, step: &RoutedMusicalEvents) {
    let released = |press: &KeyPress| {
        step.keys
            .iter()
            .any(|event| ends_its_own_press(event, press))
    };
    due.keys.retain_mut(|event| let_go_of(event, &released));
}

/// Whether `event` stays once its tile let go: a held press its tile `released` goes, a One-Shot
/// one stays marked let go.
fn let_go_of(event: &mut KeyEvent, released: &impl Fn(&KeyPress) -> bool) -> bool {
    match event {
        KeyEvent::Press(press) if released(press) => {
            press.let_go = true;
            !press.holds
        }
        _ => true,
    }
}

/// A layer's Delay and Arp queue takes presses only while it holds fewer entries than this.
const DELAYED_ENTRIES_PER_LAYER: usize = 1024;

/// Queues `events` to land `remaining_steps` from now. A full queue takes only their releases:
/// a release is never dropped, as that would leave its note hanging. The queue stays bounded
/// all the same, since releases only come from tiles going dark, at most one per tile and row
/// each step, and each waits no longer than its row's Delay and Retrig (16 + 8 steps), so past the
/// cap at most 64 tiles x 3 rows x 25 steps of releases can be waiting.
pub(super) fn queue_delayed(
    queue: &mut Vec<DelayedRoutedEvents>,
    remaining_steps: u16,
    mut events: RoutedMusicalEvents,
    queued_by: u64,
) {
    if queue.len() >= DELAYED_ENTRIES_PER_LAYER {
        events = RoutedMusicalEvents {
            keys: events
                .keys
                .into_iter()
                .filter(|event| {
                    matches!(
                        event,
                        KeyEvent::Release { .. } | KeyEvent::ReleaseAll { .. }
                    )
                })
                .collect(),
            ..RoutedMusicalEvents::default()
        };
        if events.is_empty() {
            return;
        }
    }
    queue.push(DelayedRoutedEvents {
        remaining_steps,
        events,
        queued_by,
    });
}
