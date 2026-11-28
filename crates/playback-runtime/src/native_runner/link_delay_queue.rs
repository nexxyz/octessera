//! A layer's Delay queue: what falls due at a step and how events are queued. Each On and each
//! Off plays on its own once its Delay is up; no Off is aimed at an earlier On.

use super::held_keys::KeyEvent;
use super::modulation::RoutedMusicalEvents;
use super::{DelayedRoutedEvents, NativeRunner};

impl NativeRunner {
    /// What the layer plays of its queue at a step with nothing of its own: the events whose
    /// Delay is up, through its Arp, and its Arp turns due now.
    pub(super) fn take_due_link_events(&mut self, layer_index: usize) -> RoutedMusicalEvents {
        let landed = self.take_landed_link_events(layer_index);
        let turns = self.take_due_arp_turns(layer_index);
        self.play_through_arp(layer_index, landed, turns)
    }

    /// The layer's queued events whose Delay is up at this step, before its Arp plays them.
    pub(super) fn take_landed_link_events(&mut self, layer_index: usize) -> RoutedMusicalEvents {
        let mut due = RoutedMusicalEvents::default();
        let Some(queue) = self.delayed_link_events.get_mut(layer_index) else {
            return due;
        };
        let mut kept = Vec::new();
        for mut entry in queue.drain(..) {
            entry.remaining_steps = entry.remaining_steps.saturating_sub(1);
            if entry.remaining_steps == 0 {
                due.extend(entry.events);
            } else {
                kept.push(entry);
            }
        }
        *queue = kept;
        due
    }
}

/// A layer's Delay queue takes presses only while it holds fewer entries than this.
const DELAYED_ENTRIES_PER_LAYER: usize = 1024;

/// Queues `events` to land `remaining_steps` from now, as a Retrig copy of the live key
/// `live_finger` holds when one pressed them. A full queue takes only their releases:
/// a release is never dropped, as that would leave its note hanging. The queue stays bounded
/// all the same, since releases only come from tiles going dark, at most one per tile and row
/// each step, and each waits no longer than its row's Delay and Retrig (16 + 8 steps), so past the
/// cap at most 64 tiles x 3 rows x 25 steps of releases can be waiting.
pub(super) fn queue_delayed(
    queue: &mut Vec<DelayedRoutedEvents>,
    remaining_steps: u16,
    mut events: RoutedMusicalEvents,
    live_finger: Option<super::live_keys::LiveFinger>,
    #[cfg(test)] releases: u64,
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
    #[cfg(test)]
    super::held_keys::stamp_waiting(&mut events.keys, releases);
    queue.push(DelayedRoutedEvents {
        remaining_steps,
        events,
        live_finger,
    });
}
