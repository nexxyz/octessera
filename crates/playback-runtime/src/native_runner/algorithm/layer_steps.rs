use super::{
    trigger_probability_allows, DueSteps, LandingRounds, LayerTick, LayerTicks, LinkRoutingInput,
    NativeRunner, SyncSource, TickPhase,
};
use crate::native_runner::link_events::LinkEvent;
use crate::native_runner::link_step_span::{StepSpan, POSITIONS_PER_PULSE};
use crate::native_runner::RoutedMusicalEvents;
use crate::pulse_stage_profile::PulseStage;
use platform_core::{NativeBehaviorState, TileTriggerIntent};

pub(in crate::native_runner) type ModulationUpdates = Vec<(usize, Vec<TileTriggerIntent>)>;

impl NativeRunner {
    /// Steps every due layer into `layer_ticks` one step time at a time, earliest first. Before
    /// the steps at a place layers wait for, what waits lands there. Before each step time, on
    /// the internal clock, every layer lands what its queue holds before it, each place in its
    /// own round between the step times; on an external one the pulse before a step landed that
    /// already, and what a step moved earlier leaves goes with its flush. Then the
    /// due layers land their waiting drains before any of them steps, so a drain reaching another
    /// layer's keys ends them before that layer strikes them again. Each step time's modulation,
    /// every layer's in layer order, lands before the next pulse a step can fall on, and that of a
    /// step on the last one after what lands by the end of the pulse, so what it brings due, such as the turns of an Arp it
    /// turns off and on again with the drain that change leaves, lands at the next pulse's first
    /// landing.
    pub(super) fn advance_layers(&mut self, layer_ticks: &mut [LayerTicks]) -> Result<(), String> {
        crate::pulse_stage_profile::lap(PulseStage::Link);
        for index in 0..layer_ticks.len() {
            self.start_arp_clocks(index);
        }
        self.land_drains_of_paused_notes(layer_ticks);
        crate::pulse_stage_profile::lap(PulseStage::Arp);
        let mut modulation_updates = Vec::new();
        let internal = self.transport.sync_source != SyncSource::External;
        let mut earlier = None;
        loop {
            let steps_left = self.transport.unplayed_pulse <= self.transport.swung_ppqn_pulse;
            if steps_left && !modulation_updates.is_empty() {
                self.apply_step_modulation(std::mem::take(&mut modulation_updates));
            }
            let next = self.rest_after_next_steps();
            let before_next = |at: &u64| next.is_none_or(|rest| *at <= self.step_time(rest));
            if let Some(at) = self.waited_pulse_reached().filter(before_next) {
                self.land_what_waits(at, earlier, layer_ticks)?;
                continue;
            }
            let Some(rest) = next else {
                break;
            };
            let step_time = self.step_time(rest);
            let round = (2 * step_time * POSITIONS_PER_PULSE).max(earlier.map_or(0, |e| e + 2));
            for (index, ticks) in layer_ticks.iter_mut().enumerate() {
                if internal {
                    let limit = Self::step_landing_limit(step_time);
                    let landing = LandingRounds::Between {
                        after: earlier,
                        before: round,
                    };
                    self.land_link_events(index, limit, landing, ticks);
                }
                if self.due_steps(index, rest).has(self.note_clock(index)) {
                    self.drain_before_step(index, rest, round, ticks);
                }
            }
            for (index, ticks) in layer_ticks.iter_mut().enumerate() {
                let due = self.due_steps(index, rest);
                if due.behavior || due.line {
                    let intents = self.step_layer(index, due, rest, round, ticks)?;
                    modulation_updates.extend(intents.map(|intents| (index, intents)));
                }
            }
            self.transport.unplayed_pulse = step_time + 1;
            earlier = Some(round);
        }
        let landing = if internal {
            LandingRounds::Between {
                after: earlier,
                before: u64::MAX,
            }
        } else {
            LandingRounds::With(earlier.unwrap_or(0))
        };
        self.land_by_pulse(landing, layer_ticks);
        self.apply_step_modulation(modulation_updates);
        self.transport.unplayed_pulse = self.transport.swung_ppqn_pulse + 1;
        for index in 0..layer_ticks.len() {
            self.close_arp_windows(index);
        }
        crate::pulse_stage_profile::lap(PulseStage::Arp);
        Ok(())
    }

    /// A drain a step's modulation left for a layer whose notes stand still, as where it switched the
    /// scan off under a paused behavior, has no step to wait for: it lands as the pulse starts while
    /// the layer still plays something. On a silent layer it waits until the layer goes on, so moving
    /// that layer's settings does not keep cutting what others play on its instruments.
    fn land_drains_of_paused_notes(&mut self, layer_ticks: &mut [LayerTicks]) {
        for (index, ticks) in layer_ticks.iter_mut().enumerate() {
            if self.layers[index].pending_drain.is_some()
                && self.notes_are_paused(index)
                && self.still_plays(index)
            {
                ticks.push(LayerTick {
                    offset: 0,
                    round: 0,
                    phase: TickPhase::Drain,
                    events: self.take_pending_layer_drain(index),
                });
            }
        }
    }

    /// Whether layer `index` has a key sounding, in its Arp or waiting in its queue.
    fn still_plays(&mut self, index: usize) -> bool {
        let mut pools = self.link_arp.pools[index].iter_mut();
        self.held_keys.plays_for(index)
            || !self.delayed_link_events[index].is_empty()
            || pools.any(|pool| pool.all_keys_mut().next().is_some())
    }

    /// Lands what every layer has waiting by the end of the clock pulse, in `landing`.
    fn land_by_pulse(&mut self, landing: LandingRounds, layer_ticks: &mut [LayerTicks]) {
        let pulse = self.transport.current_ppqn_pulse;
        for (index, ticks) in layer_ticks.iter_mut().enumerate() {
            let limit = self.pulse_landing_limit(index, pulse);
            self.land_link_events(index, limit, landing, ticks);
        }
    }

    /// The swung pulse a step `rest` pulses ago starts on.
    fn step_time(&self, rest: u32) -> u64 {
        self.transport
            .swung_ppqn_pulse
            .saturating_sub(u64::from(rest))
    }

    /// Before a due step of layer `index`, `rest` pulses ago, once its queue landed: the drain
    /// waiting for the step lands, in step time `round`.
    fn drain_before_step(&mut self, index: usize, rest: u32, round: u64, ticks: &mut LayerTicks) {
        let events = self.take_layer_drain(index);
        ticks.push(LayerTick {
            offset: self.swing_offset_nanos(rest),
            round,
            phase: TickPhase::Drain,
            events,
        });
    }

    /// Plays the `due` steps of layer `index` `rest` pulses ago, at step time `round`. Returns the intents of a
    /// step that plays notes for runtime modulation.
    fn step_layer(
        &mut self,
        index: usize,
        due: DueSteps,
        rest: u32,
        round: u64,
        ticks: &mut LayerTicks,
    ) -> Result<Option<Vec<TileTriggerIntent>>, String> {
        if !due.has(self.note_clock(index)) {
            self.step_behavior(index);
            return Ok(None);
        }
        let (events, intents) =
            if index != self.active_layer_index && self.inactive_layer_is_idle(index) {
                (self.idle_layer_step(index), Vec::new())
            } else {
                let transpose_offset = self.play_transpose_offset_for_layer(index);
                self.layer_step(index, due, transpose_offset)?
            };
        ticks.push(LayerTick {
            offset: self.swing_offset_nanos(rest),
            round,
            phase: TickPhase::Step,
            events,
        });
        Ok(Some(intents))
    }

    /// The `due` steps of layer `index`, once a drain waiting for its notes landed. The behavior
    /// moves first, if it is due. Then the layer plays: the releases its queue still
    /// holds and the step's own notes go together through its Arp, which then plays its turns due at
    /// the step. Returns them with the step's intents for runtime modulation.
    pub(in crate::native_runner) fn layer_step(
        &mut self,
        index: usize,
        due: DueSteps,
        transpose_offset: i8,
    ) -> Result<(RoutedMusicalEvents, Vec<TileTriggerIntent>), String> {
        let flushed = self.flush_link_events(index);
        let moved_from = match due.behavior {
            true => Some(self.layers[index].engine.model()),
            false => None,
        };
        if due.behavior {
            self.step_behavior(index);
        }
        let mut rng = self.probability_rng(index);
        let layer = &mut self.layers[index];
        let (link, probability_map) = (&layer.link, &layer.trigger_probability_map);
        crate::pulse_stage_profile::lap(PulseStage::Link);
        let plays = |intent: &TileTriggerIntent| {
            trigger_probability_allows(Some(link), Some(probability_map), &mut rng, intent)
        };
        let tick = layer.engine.play_step(moved_from, plays);
        crate::pulse_stage_profile::lap(PulseStage::Engine);
        self.store_probability_rng(index, rng);
        self.transport.layer_clocks[index].line.ticks += u64::from(due.line);
        let span = self.layer_step_span(index);
        let (lane_ends, lane_end_intents) = self.mono_lane_ends(index, &tick.unstamped_offs);
        let mut tick_events = tick.events;
        tick_events.extend(lane_ends);
        let mut event_intents = tick.event_intents;
        event_intents.extend(lane_end_intents);
        let mut landed = self.route_events_before_arp(
            index,
            LinkRoutingInput {
                events: tick_events,
                event_intents: &event_intents,
                transpose_offset,
            },
            span,
        )?;
        landed.splice(0..0, flushed.into_iter().map(LinkEvent::Release));
        crate::pulse_stage_profile::lap(PulseStage::Link);
        let events = self.play_through_arp(index, landed, span.map(StepSpan::start));
        crate::pulse_stage_profile::lap(PulseStage::Arp);
        Ok((events, tick.mapped_intents))
    }

    /// A step of layer `index`'s behavior, the same whether something plays at that moment or not.
    fn step_behavior(&mut self, index: usize) {
        crate::pulse_stage_profile::lap(PulseStage::Link);
        self.hand_over_what_is_heard(index);
        self.layers[index].engine.move_world();
        crate::pulse_stage_profile::lap(PulseStage::Engine);
        self.sync_page_rows(index);
        self.transport.layer_clocks[index].behavior.ticks += 1;
    }

    /// A `none` layer that does not scan renders an empty grid that never changes, so its ticks
    /// yield no intents, draw no probability and route nothing.
    fn inactive_layer_is_idle(&self, index: usize) -> bool {
        self.layers.get(index).is_some_and(|layer| {
            matches!(layer.engine.state(), NativeBehaviorState::None(_)) && !self.layer_scans(index)
        })
    }

    /// A step of an idle layer: its held keys may arpeggiate, or wait on its Delay.
    fn idle_layer_step(&mut self, index: usize) -> RoutedMusicalEvents {
        let flushed = self.flush_link_events(index).into_iter();
        let landed = flushed.map(LinkEvent::Release).collect();
        self.transport.layer_clocks[index].behavior.ticks += 1;
        let at = self.layer_step_span(index).map(StepSpan::start);
        crate::pulse_stage_profile::lap(PulseStage::Link);
        self.play_through_arp(index, landed, at)
    }

    /// Lands each step's modulation in order. A drain it reaches waits for its layer's next
    /// step: the step's own notes sound after their modulation, so a drain now would miss them.
    pub(in crate::native_runner) fn apply_step_modulation(
        &mut self,
        modulation_updates: ModulationUpdates,
    ) {
        crate::pulse_stage_profile::lap(PulseStage::Link);
        self.transport.step_modulation = true;
        for (index, mapped_intents) in modulation_updates {
            self.apply_runtime_modulation(&mapped_intents, index);
        }
        self.transport.step_modulation = false;
        crate::pulse_stage_profile::lap(PulseStage::Modulation);
    }
}
