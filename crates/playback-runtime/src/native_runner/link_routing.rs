use super::held_keys::{KeyEvent, KeyPress};
use super::modulation::sampler::event_channel;
use super::modulation::{apply_sampler_assignments_for_instruments_routed, RoutedMusicalEvents};
use super::tick_keys::{ends_its_own_press, releases};
use super::{ArpMode, DelayedRoutedEvents, LinkEventTiming, NativeRunner};
use platform_core::{MusicalEvent, NoteBehavior, TileTriggerIntent, TileTriggerKind};

pub(super) struct LinkRoutingInput<'a> {
    pub(super) events: Vec<MusicalEvent>,
    pub(super) event_intents: &'a [Option<TileTriggerIntent>],
    pub(super) transpose_offset: i8,
}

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

    #[cfg(test)]
    pub(super) fn take_due_link_events(&mut self, layer_index: usize) -> RoutedMusicalEvents {
        let mut due = RoutedMusicalEvents::default();
        for entry in self.take_due_link_entries(layer_index) {
            due.extend(entry.events);
        }
        due
    }

    /// Drops the layer's pending notes, all but their releases, which it returns: a release that
    /// waits for its row's Delay still lands when its queue goes.
    pub(super) fn clear_delayed_link_events_for_layer(
        &mut self,
        layer_index: usize,
    ) -> Vec<KeyEvent> {
        let Some(queue) = self.delayed_link_events.get_mut(layer_index) else {
            return Vec::new();
        };
        queue
            .drain(..)
            .flat_map(|entry| entry.events.keys)
            .filter(|event| {
                matches!(
                    event,
                    KeyEvent::Release { .. } | KeyEvent::ReleaseAll { .. }
                )
            })
            .collect()
    }

    fn apply_link_timing_with_sense(
        &mut self,
        context: &GroupRouting<'_>,
        intents: &[TileTriggerIntent],
        routed: RoutedMusicalEvents,
    ) -> RoutedMusicalEvents {
        let (layer_index, sense) = (context.layer_index, context.sense);
        if routed.is_empty() {
            return routed;
        }
        let timing = link_timing_for_intents(sense, intents);
        self.cancel_pending_delayed_hold_note_ons_after(layer_index, &routed, timing.delay_steps);
        if timing.delay_steps == 0 {
            let landed = routed
                .keys
                .iter()
                .filter_map(|event| match event {
                    KeyEvent::Press(press) => Some((self.link_route_calls, press.clone())),
                    _ => None,
                })
                .collect::<Vec<_>>();
            self.drop_releases_struck_by(layer_index, &landed);
        }
        let retrigger_count = if presses_a_held_key(&routed) {
            0
        } else {
            timing.retrigger_count
        };
        if let Some(link) = sense.filter(|link| link.arp.mode != ArpMode::None) {
            return self.apply_link_arp_timing(context, timing, link, routed);
        }
        if timing.delay_steps == 0 && retrigger_count == 0 {
            return routed;
        }
        let mut immediate = RoutedMusicalEvents::default();
        if timing.delay_steps == 0 {
            immediate.extend(routed.clone());
        }
        if let Some(queue) = self.delayed_link_events.get_mut(layer_index) {
            let first_repeat = if timing.delay_steps == 0 { 1 } else { 0 };
            for repeat in first_repeat..=retrigger_count {
                queue_delayed(
                    queue,
                    u16::from(timing.delay_steps.saturating_add(repeat)),
                    routed.clone(),
                    self.link_route_calls,
                );
            }
        }
        immediate
    }

    /// A release drops the layer's pending held presses of its key due after it, which would
    /// otherwise start a note its release already passed; a held press is one that will hold its
    /// key when it lands.
    fn cancel_pending_delayed_hold_note_ons_after(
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
    fn drop_releases_struck_by(&mut self, layer_index: usize, landed: &[(u64, KeyPress)]) {
        if landed.is_empty() {
            return;
        }
        let Some(queue) = self.delayed_link_events.get_mut(layer_index) else {
            return;
        };
        let waiting = queue
            .iter()
            .flat_map(|entry| {
                entry.events.keys.iter().filter_map(|event| match event {
                    KeyEvent::Press(press) => Some((entry.queued_by, press.clone())),
                    _ => None,
                })
            })
            .collect::<Vec<_>>();
        queue.retain_mut(|entry| {
            let queued_by = entry.queued_by;
            entry.events.keys.retain(|event| {
                !matches!(event, KeyEvent::Release { .. })
                    || waiting.iter().any(|(pressed_by, press)| {
                        *pressed_by <= queued_by && ends_its_own_press(event, press)
                    })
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

    /// Routes with the runner's instrument slots and layers lent out for the call instead of
    /// cloning the instruments and Link per tick or press; routing never reads `self.instruments`
    /// or `self.layers`.
    pub(super) fn route_events_with_link_timing(
        &mut self,
        layer_index: usize,
        input: LinkRoutingInput<'_>,
    ) -> Result<RoutedMusicalEvents, String> {
        self.link_route_calls = self.link_route_calls.wrapping_add(1);
        let mut routed = RoutedMusicalEvents::default();
        routed.extend(self.take_layer_drain(layer_index));
        let mono_intents;
        let input = match self.mono_lane_events(layer_index, &input.events, input.event_intents) {
            Some((events, event_intents)) => {
                mono_intents = event_intents;
                LinkRoutingInput {
                    events,
                    event_intents: &mono_intents,
                    transpose_offset: input.transpose_offset,
                }
            }
            None => input,
        };
        let instruments = std::mem::take(&mut self.instruments);
        let layers = std::mem::take(&mut self.layers);
        let step = self.route_with_instruments(
            layer_index,
            input,
            &instruments,
            layers.get(layer_index).map(|layer| &layer.link),
        );
        self.instruments = instruments;
        self.layers = layers;
        routed.extend(step?);
        self.drop_muted_midi_note_ons(&mut routed);
        Ok(routed)
    }

    fn route_with_instruments(
        &mut self,
        layer_index: usize,
        input: LinkRoutingInput<'_>,
        instruments: &[super::NativeInstrumentSlot],
        sense: Option<&super::NativeLinkLayer>,
    ) -> Result<RoutedMusicalEvents, String> {
        let LinkRoutingInput {
            events,
            event_intents,
            transpose_offset,
            ..
        } = input;
        if events.len() != event_intents.len() {
            return Err(format!(
                "event intent metadata length mismatch before Link routing: events={}, intents={}",
                events.len(),
                event_intents.len()
            ));
        }
        let mut out = RoutedMusicalEvents::default();
        let context = GroupRouting {
            layer_index,
            instruments,
            sense,
            transpose_offset,
            midi_drum_channels: super::midi_drum::midi_drum_channels(instruments),
            bpm: self.clock_bpm(),
        };
        if sense.is_some_and(|link| link.arp.mode != ArpMode::None) {
            for group in arp_batches(&events, event_intents) {
                let grouped_events = group.iter().map(|&index| events[index].clone()).collect();
                let grouped_intents = group
                    .iter()
                    .filter_map(|&index| event_intents[index].clone())
                    .collect::<Vec<_>>();
                out.extend(self.route_group(&context, grouped_events, &grouped_intents));
            }
            return Ok(out);
        }
        let mut event_index = 0;
        while event_index < events.len() {
            let Some(Some(intent)) = event_intents.get(event_index) else {
                let event = vec![events[event_index].clone()];
                out.extend(self.route_group(&context, event, &[]));
                event_index += 1;
                continue;
            };
            let mapping_context = event_channel(&events[event_index]);
            let mut end = event_index + 1;
            while end < events.len()
                && event_intents
                    .get(end)
                    .and_then(Clone::clone)
                    .is_some_and(|next| {
                        next.kind == intent.kind && event_channel(&events[end]) == mapping_context
                    })
            {
                end += 1;
            }
            let grouped_intents: Vec<TileTriggerIntent> = event_intents[event_index..end]
                .iter()
                .filter_map(Clone::clone)
                .collect();
            let grouped_events = events[event_index..end].to_vec();
            out.extend(self.route_group(&context, grouped_events, &grouped_intents));
            event_index = end;
        }
        Ok(out)
    }

    /// Routes one group of a step's events: one kind on one instrument, or one event that
    /// carries no tile.
    fn route_group(
        &mut self,
        context: &GroupRouting<'_>,
        events: Vec<MusicalEvent>,
        intents: &[TileTriggerIntent],
    ) -> RoutedMusicalEvents {
        #[cfg_attr(not(test), allow(unused_mut))]
        let mut routed = apply_sampler_assignments_for_instruments_routed(
            events,
            intents,
            0,
            context.instruments,
            context.sense,
            context.transpose_offset,
            context.bpm,
        );
        #[cfg(test)]
        for event in &mut routed.keys {
            if let KeyEvent::Press(press) = event {
                press.layer = Some(context.layer_index);
            }
        }
        if intents.is_empty() {
            self.cancel_pending_delayed_hold_note_ons_after(context.layer_index, &routed, 0);
            return routed;
        }
        self.apply_link_timing_with_sense(context, intents, routed)
    }
}

pub(super) struct GroupRouting<'a> {
    pub(super) layer_index: usize,
    pub(super) instruments: &'a [super::NativeInstrumentSlot],
    pub(super) sense: Option<&'a super::NativeLinkLayer>,
    pub(super) transpose_offset: i8,
    pub(super) midi_drum_channels: u16,
    pub(super) bpm: f64,
}

/// An arp orders one step's notes as one batch, so its groups gather every event of one kind and
/// instrument across the step. Events without a tile go first, then the groups that start with a
/// note-off, so a release never lands after a note-on of the same pitch.
fn arp_batches(events: &[MusicalEvent], intents: &[Option<TileTriggerIntent>]) -> Vec<Vec<usize>> {
    let mut batches: Vec<((TileTriggerKind, u8), Vec<usize>)> = Vec::new();
    let mut untagged = Vec::new();
    for (index, event) in events.iter().enumerate() {
        let Some(Some(intent)) = intents.get(index) else {
            untagged.push(vec![index]);
            continue;
        };
        let group = (intent.kind, event_channel(event));
        match batches.iter_mut().find(|(key, _)| *key == group) {
            Some((_, members)) => members.push(index),
            None => batches.push((group, vec![index])),
        }
    }
    let (releases, rest): (Vec<_>, Vec<_>) = batches
        .into_iter()
        .map(|(_, members)| members)
        .partition(|members| matches!(events[members[0]], MusicalEvent::NoteOff { .. }));
    untagged.into_iter().chain(releases).chain(rest).collect()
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

/// A press of a key that its instrument holds until a release; a Retrig repeats none of them.
fn presses_a_held_key(events: &RoutedMusicalEvents) -> bool {
    events
        .keys
        .iter()
        .any(|event| matches!(event, KeyEvent::Press(press) if press.holds))
}

fn link_timing_for_intents(
    layer: Option<&super::NativeLinkLayer>,
    intents: &[TileTriggerIntent],
) -> LinkEventTiming {
    let Some(layer) = layer else {
        return LinkEventTiming::default();
    };
    match intents.first().map(|intent| intent.kind) {
        Some(TileTriggerKind::Activate) => layer.activate_timing,
        Some(TileTriggerKind::Stable) => layer.stable_timing,
        Some(TileTriggerKind::Deactivate) => layer.deactivate_timing,
        None => LinkEventTiming::default(),
    }
}
