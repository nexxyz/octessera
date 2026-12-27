use super::{
    trigger_probability_allows, LandingRounds, LayerTick, LayerTicks, LinkRoutingInput,
    NativeRunner, ScanMode, SyncSource, TickPhase,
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
            let next = (0..layer_ticks.len())
                .filter_map(|index| self.rest_after_next_step(index))
                .max();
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
                if self.rest_after_next_step(index) == Some(rest) {
                    self.drain_before_step(index, rest, round, ticks);
                }
            }
            for (index, ticks) in layer_ticks.iter_mut().enumerate() {
                if self.rest_after_next_step(index) == Some(rest) {
                    let intents = self.step_layer(index, round, ticks)?;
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

    /// How many pulses ago layer `index`'s next step fell, if it is due.
    fn rest_after_next_step(&self, index: usize) -> Option<u32> {
        self.transport.layer_pulse_accumulators[index]
            .checked_sub(self.step_pulses_for_layer(index))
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

    /// Plays the next due step of layer `index`, in step time `round`. Returns the step's intents
    /// for runtime modulation.
    fn step_layer(
        &mut self,
        index: usize,
        round: u64,
        ticks: &mut LayerTicks,
    ) -> Result<Vec<TileTriggerIntent>, String> {
        self.transport.layer_pulse_accumulators[index] -= self.step_pulses_for_layer(index);
        let rest = self.transport.layer_pulse_accumulators[index];
        let offset = self.swing_offset_nanos(rest);
        let paused = self.play_live.launch[index].paused;
        let (events, intents) =
            if paused || index != self.active_layer_index && self.inactive_layer_is_idle(index) {
                (self.idle_layer_step(index), Vec::new())
            } else {
                let transpose_offset = self.play_transpose_offset_for_layer(index);
                self.layer_step(index, transpose_offset)?
            };
        ticks.push(LayerTick {
            offset,
            round,
            phase: TickPhase::Step,
            events,
        });
        Ok(intents)
    }

    /// One step of layer `index`, once a drain waiting for it landed: the engine steps, and the
    /// releases its queue still holds and the step's own notes go together through its Arp, which
    /// then plays its turns due at the step. Returns them with the step's intents for runtime
    /// modulation.
    pub(in crate::native_runner) fn layer_step(
        &mut self,
        index: usize,
        transpose_offset: i8,
    ) -> Result<(RoutedMusicalEvents, Vec<TileTriggerIntent>), String> {
        let flushed = self.flush_link_events(index);
        let mut rng = self.probability_rng(index);
        let layer = &mut self.layers[index];
        let (link, probability_map) = (&layer.link, &layer.trigger_probability_map);
        crate::pulse_stage_profile::lap(PulseStage::Link);
        let plays = |intent: &TileTriggerIntent| {
            trigger_probability_allows(Some(link), Some(probability_map), &mut rng, intent)
        };
        let tick = if self.play_live.launch[index].frozen {
            layer.engine.miss_step(false, true);
            layer.engine.tick_over_still_world(plays)?
        } else {
            layer.engine.tick_filtered(plays)?
        };
        crate::pulse_stage_profile::lap(PulseStage::Engine);
        self.store_probability_rng(index, rng);
        self.sync_page_rows(index);
        self.count_layer_step(index);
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

    /// A `none` layer that does not scan renders an empty grid that never changes, so its ticks
    /// yield no intents, draw no probability and route nothing.
    fn inactive_layer_is_idle(&self, index: usize) -> bool {
        self.layers.get(index).is_some_and(|layer| {
            matches!(layer.engine.state(), NativeBehaviorState::None(_))
                && layer.link.scan_mode != ScanMode::Scanning
        })
    }

    /// A step of an idle layer, or of a paused one, which counts the step it does not play unless
    /// it goes on where it stopped: a scan with Change At at `step`.
    fn idle_layer_step(&mut self, index: usize) -> RoutedMusicalEvents {
        let landed = RoutedMusicalEvents {
            keys: self.flush_link_events(index),
            ..RoutedMusicalEvents::default()
        };
        crate::pulse_stage_profile::lap(PulseStage::Link);
        let layer = &mut self.layers[index];
        if !self.play_live.launch[index].paused {
            layer.engine.advance_interpretation_tick();
        } else if layer.link.keeps_time() {
            layer.engine.miss_step(true, true);
        }
        crate::pulse_stage_profile::lap(PulseStage::Engine);
        self.count_layer_step(index);
        let at = self.layer_step_span(index).map(StepSpan::start);
        crate::pulse_stage_profile::lap(PulseStage::Link);
        self.play_through_arp(index, landed, at)
    }

    fn count_layer_step(&mut self, index: usize) {
        if let Some(layer_tick) = self.transport.layer_ticks.get_mut(index) {
            *layer_tick = layer_tick.saturating_add(1);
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
