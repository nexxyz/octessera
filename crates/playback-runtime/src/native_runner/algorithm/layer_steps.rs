use super::{
    trigger_probability_allows, DueSteps, LandingRounds, LayerClock, LayerTick, LayerTicks,
    LinkRoutingInput, NativeRunner, SyncSource, TickPhase,
};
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
    /// every layer's in layer order, lands before the next step time, and the last one's after
    /// what lands by the end of the pulse, so what it brings due, such as the turns of an Arp it
    /// turns off and on again with the drain that change leaves, lands at the next pulse's first
    /// landing.
    pub(super) fn advance_layers(&mut self, layer_ticks: &mut [LayerTicks]) -> Result<(), String> {
        crate::pulse_stage_profile::lap(PulseStage::Link);
        for index in 0..layer_ticks.len() {
            self.start_arp_clocks(index);
        }
        crate::pulse_stage_profile::lap(PulseStage::Arp);
        let mut modulation_updates = Vec::new();
        let internal = self.transport.sync_source != SyncSource::External;
        let mut earlier = None;
        loop {
            let next = self.rest_after_next_steps();
            if next.is_some() && !modulation_updates.is_empty() {
                self.apply_step_modulation(std::mem::take(&mut modulation_updates));
            }
            let before_next = |at: &u64| next.is_none_or(|rest| *at <= self.step_time(rest));
            if let Some(at) = self.waited_pulse_reached().filter(before_next) {
                self.land_what_waits(at, earlier, layer_ticks)?;
                continue;
            }
            let Some(rest) = next else {
                break;
            };
            self.transport.unstepped_pulses = rest;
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
                    let intents = self.step_layer(index, due, round, ticks)?;
                    modulation_updates.push((index, intents));
                }
            }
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
        self.transport.unstepped_pulses = 0;
        for index in 0..layer_ticks.len() {
            self.close_arp_windows(index);
        }
        crate::pulse_stage_profile::lap(PulseStage::Arp);
        Ok(())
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

    /// Plays the `due` steps of layer `index` at step time `round`. Returns their intents for runtime
    /// modulation.
    fn step_layer(
        &mut self,
        index: usize,
        due: DueSteps,
        round: u64,
        ticks: &mut LayerTicks,
    ) -> Result<Vec<TileTriggerIntent>, String> {
        let mut rest = 0;
        for clock in LayerClock::ALL.into_iter().filter(|clock| due.has(*clock)) {
            let step = self.step_pulses(index, clock);
            let count = self.transport.layer_clocks[index].count_mut(clock);
            count.pulses -= step;
            rest = count.pulses;
        }
        let offset = self.swing_offset_nanos(rest);
        let paused = self.play_live.launch[index].paused;
        let (events, intents) =
            if paused || index != self.active_layer_index && self.inactive_layer_is_idle(index) {
                (self.idle_layer_step(index, due), Vec::new())
            } else {
                let transpose_offset = self.play_transpose_offset_for_layer(index);
                self.layer_step(index, due, transpose_offset)?
            };
        ticks.push(LayerTick {
            offset,
            round,
            phase: TickPhase::Step,
            events,
        });
        Ok(intents)
    }

    /// The `due` steps of layer `index`, once a drain waiting for its notes landed. The behavior
    /// moves first, unless its world is frozen, and between two steps of the scan line that is all.
    /// Then the layer plays: the releases its queue still holds and the step's own notes go together
    /// through its Arp, which then plays its turns due at the step. Returns them with the step's
    /// intents for runtime modulation.
    pub(in crate::native_runner) fn layer_step(
        &mut self,
        index: usize,
        due: DueSteps,
        transpose_offset: i8,
    ) -> Result<(RoutedMusicalEvents, Vec<TileTriggerIntent>), String> {
        let stands_still = self.world_is_frozen(index);
        let moves = due.behavior && !stands_still;
        if due.behavior && stands_still {
            self.layers[index].engine.pass_world_step();
        }
        if !due.has(self.note_clock(index)) {
            return Ok((self.step_between_notes(index, moves)?, Vec::new()));
        }
        let flushed = self.flush_link_events(index);
        let mut rng = self.probability_rng(index);
        let layer = &mut self.layers[index];
        let (link, probability_map) = (&layer.link, &layer.trigger_probability_map);
        crate::pulse_stage_profile::lap(PulseStage::Link);
        let plays = |intent: &TileTriggerIntent| {
            trigger_probability_allows(Some(link), Some(probability_map), &mut rng, intent)
        };
        let tick = if moves {
            layer.engine.tick_filtered(plays)?
        } else {
            layer.engine.tick_over_still_world(plays)?
        };
        crate::pulse_stage_profile::lap(PulseStage::Engine);
        self.store_probability_rng(index, rng);
        self.sync_page_rows(index);
        self.count_layer_steps(index, due);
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
        landed.keys.splice(0..0, flushed);
        crate::pulse_stage_profile::lap(PulseStage::Link);
        let mut events = self.play_through_arp(index, landed, span.map(StepSpan::start));
        events.extend(self.play_live_tiles(index, &tick.live_tiles, span).0);
        crate::pulse_stage_profile::lap(PulseStage::Arp);
        Ok((events, tick.mapped_intents))
    }

    /// A step of layer `index`'s behavior between two of its scan line, which moves the world if it
    /// `moves` and plays only what the behavior plays live, as a press does.
    fn step_between_notes(
        &mut self,
        index: usize,
        moves: bool,
    ) -> Result<RoutedMusicalEvents, String> {
        crate::pulse_stage_profile::lap(PulseStage::Link);
        let live_tiles = match moves {
            true => self.layers[index].engine.move_world()?,
            false => Vec::new(),
        };
        crate::pulse_stage_profile::lap(PulseStage::Engine);
        self.sync_page_rows(index);
        self.transport.layer_clocks[index].behavior.ticks += 1;
        if live_tiles.is_empty() {
            return Ok(RoutedMusicalEvents::default());
        }
        let mut events = self.take_layer_drain(index);
        let span = self.layer_rest_of_step(index);
        events.extend(self.play_live_tiles(index, &live_tiles, span).0);
        Ok(events)
    }

    /// A `none` layer that does not scan renders an empty grid that never changes, so its ticks
    /// yield no intents, draw no probability and route nothing.
    fn inactive_layer_is_idle(&self, index: usize) -> bool {
        self.layers.get(index).is_some_and(|layer| {
            matches!(layer.engine.state(), NativeBehaviorState::None(_)) && !self.layer_scans(index)
        })
    }

    /// The `due` steps of an idle layer, or of a paused one, which counts those it does not play: the
    /// behavior's always, the line's unless with Change At at `step` it goes on where it stopped.
    fn idle_layer_step(&mut self, index: usize, due: DueSteps) -> RoutedMusicalEvents {
        let layer = &mut self.layers[index];
        if self.play_live.launch[index].paused {
            if due.behavior {
                layer.engine.pass_world_step();
            }
            if due.line && layer.link.keeps_time() {
                layer.engine.pass_line_step();
            }
        }
        crate::pulse_stage_profile::lap(PulseStage::Engine);
        self.count_layer_steps(index, due);
        if !due.has(self.note_clock(index)) {
            return RoutedMusicalEvents::default();
        }
        let landed = RoutedMusicalEvents {
            keys: self.flush_link_events(index),
            ..RoutedMusicalEvents::default()
        };
        let at = self.layer_step_span(index).map(StepSpan::start);
        crate::pulse_stage_profile::lap(PulseStage::Link);
        self.play_through_arp(index, landed, at)
    }

    fn count_layer_steps(&mut self, index: usize, due: DueSteps) {
        for clock in LayerClock::ALL.into_iter().filter(|clock| due.has(*clock)) {
            self.transport.layer_clocks[index].count_mut(clock).ticks += 1;
        }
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
