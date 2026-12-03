use super::held_keys::KeyEvent;
use super::link_step_span::StepSpan;
use super::modulation::sampler::event_channel;
use super::modulation::{apply_sampler_assignments_for_instruments_routed, RoutedMusicalEvents};
use super::{LinkEventTiming, NativeRunner};
use platform_core::{MusicalEvent, TileTriggerIntent, TileTriggerKind, WaitingOffs};

pub(super) struct LinkRoutingInput<'a> {
    pub(super) events: Vec<MusicalEvent>,
    pub(super) event_intents: &'a [Option<TileTriggerIntent>],
    pub(super) transpose_offset: i8,
}

impl NativeRunner {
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
            .filter(|event| matches!(event, KeyEvent::Release { .. }))
            .collect()
    }

    fn apply_link_timing_with_sense(
        &mut self,
        context: &GroupRouting<'_>,
        intents: &[TileTriggerIntent],
        mut routed: RoutedMusicalEvents,
    ) -> RoutedMusicalEvents {
        if routed.is_empty() {
            return routed;
        }
        let timing = link_timing_for_intents(context.sense, intents);
        let span = context
            .span
            .filter(|_| timing != LinkEventTiming::default())
            .filter(|span| self.span_fits_later_hits(*span));
        let now = span.is_none_or(|span| {
            let mut hits = span.hits(timing.delay, timing.retrigger_count).peekable();
            let mut last = None;
            while let Some(due) =
                hits.next_if(|due| self.sounds_at_once(context.layer_index, span, *due))
            {
                last = Some(due);
            }
            if hits.peek().is_some() {
                mark_arp_gaps(&mut routed, context.sense, span, timing, last);
            }
            self.queue_link_events(context.layer_index, hits, &routed, None);
            last.is_some()
        });
        if !now {
            return RoutedMusicalEvents::default();
        }
        self.drop_released_tiles(context.layer_index, &routed.keys);
        routed
    }

    /// Routes events outside a step, their Delay and Retrig taking the rest of the layer's step,
    /// and plays what lands at once through the layer's Arp.
    pub(super) fn route_events_with_link_timing(
        &mut self,
        layer_index: usize,
        input: LinkRoutingInput<'_>,
    ) -> Result<RoutedMusicalEvents, String> {
        let span = self.layer_rest_of_step(layer_index);
        let landed = self.route_events_before_arp(layer_index, input, span)?;
        Ok(self.play_through_arp(layer_index, landed, self.arp_now()))
    }

    /// Ends at once, whatever the Off row's Delay, the Link notes whose Offs still waited on a
    /// Looper tile a key went down on, dropping the tile's Retrig copies and Arp key; on the
    /// key's own Live Inst its strike already ends them, so no release goes there to cut it.
    /// Take the layer's drain first: its releases go through here unfiltered otherwise.
    pub(super) fn end_waiting_link_offs(
        &mut self,
        layer_index: usize,
        waiting: WaitingOffs,
    ) -> Result<RoutedMusicalEvents, String> {
        if waiting.is_empty() {
            return Ok(RoutedMusicalEvents::default());
        }
        let (events, event_intents): (Vec<_>, Vec<_>) = waiting.into_iter().unzip();
        let input = LinkRoutingInput {
            events,
            event_intents: &event_intents,
            transpose_offset: self.play_transpose_offset_for_layer(layer_index),
        };
        let landed = self.route_events_before_arp(layer_index, input, None)?;
        let mut ended = self.play_through_arp(layer_index, landed, self.arp_now());
        let live_slot = self.layers[layer_index].link.live_slot;
        ended.keys.retain(
            |key| !matches!(key, KeyEvent::Release { slot, .. } if usize::from(*slot) == live_slot),
        );
        Ok(ended)
    }

    /// Routes with the runner's instrument slots and layers lent out for the call instead of
    /// cloning the instruments and Link per tick or press; routing never reads `self.instruments`
    /// or `self.layers`. Delay and Retrig place their hits in `span`; with none, as while the
    /// transport is not playing, everything lands at once. Returns what lands at once, before the
    /// layer's Arp plays it.
    pub(super) fn route_events_before_arp(
        &mut self,
        layer_index: usize,
        input: LinkRoutingInput<'_>,
        span: Option<StepSpan>,
    ) -> Result<RoutedMusicalEvents, String> {
        self.start_link_routing();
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
        let context = GroupRouting {
            layer_index,
            instruments: &instruments,
            sense: layers.get(layer_index).map(|layer| &layer.link),
            transpose_offset: input.transpose_offset,
            span,
        };
        let step = self.route_with_instruments(input, &context);
        self.instruments = instruments;
        self.layers = layers;
        routed.extend(step?);
        Ok(routed)
    }

    fn route_with_instruments(
        &mut self,
        input: LinkRoutingInput<'_>,
        context: &GroupRouting<'_>,
    ) -> Result<RoutedMusicalEvents, String> {
        let LinkRoutingInput {
            events,
            event_intents,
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
        let mut event_index = 0;
        while event_index < events.len() {
            let Some(Some(intent)) = event_intents.get(event_index) else {
                let event = vec![events[event_index].clone()];
                out.extend(self.route_group(context, event, &[]));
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
            out.extend(self.route_group(context, grouped_events, &grouped_intents));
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
        let routed = apply_sampler_assignments_for_instruments_routed(
            events,
            intents,
            0,
            context.instruments,
            context.sense,
            context.transpose_offset,
        );
        #[cfg(test)]
        let routed = super::held_keys::tag_layer(routed, context.layer_index);
        if intents.is_empty() {
            return routed;
        }
        self.apply_link_timing_with_sense(context, intents, routed)
    }
}

struct GroupRouting<'a> {
    layer_index: usize,
    instruments: &'a [super::NativeInstrumentSlot],
    sense: Option<&'a super::NativeLinkLayer>,
    transpose_offset: i8,
    span: Option<StepSpan>,
}

/// Marks each press in `routed` with where its hits under `timing` start in `span` and the time
/// between them, when `sense`'s Arp is on and copies of it wait to land, so each earlier hit keeps
/// its key in the pool for the Arp Gate of the gap and the last one until its Off; a press that
/// sounds the hits up to `at` with it keeps its key for the Gate of the gap after that one.
pub(super) fn mark_arp_gaps(
    routed: &mut RoutedMusicalEvents,
    sense: Option<&super::NativeLinkLayer>,
    span: StepSpan,
    timing: LinkEventTiming,
    at: Option<u64>,
) {
    if sense.is_none_or(|sense| sense.arp.mode == super::ArpMode::None) {
        return;
    }
    let first = span
        .hits(timing.delay, timing.retrigger_count)
        .next()
        .unwrap_or(span.start());
    let hit = super::link_arp_pool::ArpGap {
        gap: span.hit_gap(timing.delay, timing.retrigger_count),
        first,
        end: span.end(),
        at,
    };
    for event in &mut routed.keys {
        if let KeyEvent::Press(press) = event {
            press.arp_gap = Some(hit);
        }
    }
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
