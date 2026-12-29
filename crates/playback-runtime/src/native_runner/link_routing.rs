use super::delay_stamps::DelayStamp;
use super::held_keys::KeyEvent;
use super::link_step_span::StepSpan;
use super::modulation::tile_routing::event_channel;
use super::modulation::{route_tile_events, RoutedMusicalEvents};
use super::{ArpMode, NativeRunner, ScanMode};
use platform_core::{MusicalEvent, TileTriggerIntent, WaitingOffs};

pub(super) struct LinkRoutingInput<'a> {
    pub(super) events: Vec<MusicalEvent>,
    pub(super) event_intents: &'a [Option<TileTriggerIntent>],
    pub(super) transpose_offset: i8,
}

impl NativeRunner {
    /// Drops the layer's pending notes, all but their releases, which it returns: a release that
    /// waits for its tile's Delay Stamp still lands when its queue goes.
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

    /// Plays a group of one stamp's tile events at once or queues them for its Delay and Retrig
    /// hits in the step; copies are the routed events as they are, so they never roll
    /// probability again.
    fn apply_link_timing_with_sense(
        &mut self,
        context: &GroupRouting<'_>,
        stamp: u8,
        mut routed: RoutedMusicalEvents,
    ) -> RoutedMusicalEvents {
        if routed.is_empty() {
            return routed;
        }
        let timing = context
            .sense
            .map(|link| link.stamp_timing(stamp))
            .unwrap_or_default();
        let span = context
            .span
            .filter(|_| timing != DelayStamp::default())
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
        let arp = (context.sense).is_some_and(|link| link.arp.mode != ArpMode::None);
        self.drop_released_tiles(context.layer_index, &routed.keys, arp);
        routed
    }

    /// Ends at once, whatever its tile's Delay Stamp, the Link notes whose Offs still waited on a
    /// tile a key went down on, of a behavior whose every press is a note of its own, dropping the
    /// tile's Retrig copies and Arp key. They end before the key's own press sounds, so on its Live
    /// Inst they never cut the key itself.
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
        Ok(self.play_through_arp(layer_index, landed, self.arp_now()))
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
        let mono_intents;
        let (input, stamps) =
            match self.mono_lane_events(layer_index, &input.events, input.event_intents) {
                Some((events, event_intents, stamps)) => {
                    mono_intents = event_intents;
                    let input = LinkRoutingInput {
                        events,
                        event_intents: &mono_intents,
                        transpose_offset: input.transpose_offset,
                    };
                    (input, stamps)
                }
                None => {
                    let stamps = self.layers.get(layer_index).map_or_else(Vec::new, |layer| {
                        input
                            .event_intents
                            .iter()
                            .map(|intent| layer.link.intent_stamp(intent.as_ref()))
                            .collect()
                    });
                    (input, stamps)
                }
            };
        if let Some(layer) = self.layers.get_mut(layer_index) {
            if layer.link.scan_mode == ScanMode::Scanning {
                let engine = &mut layer.engine;
                engine.note_scanned_events(&input.events, input.event_intents);
            }
        }
        let instruments = std::mem::take(&mut self.instruments);
        let layers = std::mem::take(&mut self.layers);
        let context = GroupRouting {
            layer_index,
            instruments: &instruments,
            sense: layers.get(layer_index).map(|layer| &layer.link),
            transpose_offset: input.transpose_offset,
            span,
            stamps: &stamps,
        };
        let routed = self.route_with_instruments(input, &context);
        self.instruments = instruments;
        self.layers = layers;
        routed
    }

    /// Routes the step's events in groups of one kind, instrument and Delay Stamp.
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
        let stamp_of = |index: usize| context.stamps.get(index).copied().unwrap_or(0);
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
                out.extend(self.route_group(context, event, &[], 0));
                event_index += 1;
                continue;
            };
            let mapping_context = event_channel(&events[event_index]);
            let stamp = stamp_of(event_index);
            let mut end = event_index + 1;
            while end < events.len()
                && event_intents
                    .get(end)
                    .and_then(Clone::clone)
                    .is_some_and(|next| {
                        next.kind == intent.kind
                            && event_channel(&events[end]) == mapping_context
                            && stamp_of(end) == stamp
                    })
            {
                end += 1;
            }
            let grouped_intents: Vec<TileTriggerIntent> = event_intents[event_index..end]
                .iter()
                .filter_map(Clone::clone)
                .collect();
            let grouped_events = events[event_index..end].to_vec();
            out.extend(self.route_group(context, grouped_events, &grouped_intents, stamp));
            event_index = end;
        }
        Ok(out)
    }

    /// Routes one group of a step's events: one kind on one instrument from tiles of one Delay
    /// Stamp, or one event that carries no tile.
    fn route_group(
        &mut self,
        context: &GroupRouting<'_>,
        events: Vec<MusicalEvent>,
        intents: &[TileTriggerIntent],
        stamp: u8,
    ) -> RoutedMusicalEvents {
        let routed = route_tile_events(
            events,
            intents,
            0,
            context.instruments,
            context.sense,
            context.transpose_offset,
        );
        let routed = super::held_keys::tag_layer(routed, context.layer_index);
        if intents.is_empty() {
            return routed;
        }
        self.apply_link_timing_with_sense(context, stamp, routed)
    }
}

struct GroupRouting<'a> {
    layer_index: usize,
    instruments: &'a [super::NativeInstrumentSlot],
    sense: Option<&'a super::NativeLinkLayer>,
    transpose_offset: i8,
    span: Option<StepSpan>,
    /// Each event's Delay Stamp.
    stamps: &'a [u8],
}

/// Marks each press in `routed` with where its hits under `timing` start in `span` and the time
/// between them, when `sense`'s Arp is on and copies of it wait to land, so each earlier hit keeps
/// its key in the pool for the Arp Gate of the gap and the last one until its Off; a press that
/// sounds the hits up to `at` with it keeps its key for the Gate of the gap after that one.
pub(super) fn mark_arp_gaps(
    routed: &mut RoutedMusicalEvents,
    sense: Option<&super::NativeLinkLayer>,
    span: StepSpan,
    timing: DelayStamp,
    at: Option<u64>,
) {
    if sense.is_none_or(|sense| sense.arp.mode == ArpMode::None) {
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
