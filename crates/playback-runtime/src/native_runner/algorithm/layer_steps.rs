use super::{
    trigger_probability_allows, LandingRounds, LayerTick, LayerTicks, LinkRoutingInput,
    NativeRunner, ScanMode, SyncSource, TickPhase,
};
use crate::native_runner::link_step_span::{StepSpan, POSITIONS_PER_PULSE};
use crate::native_runner::RoutedMusicalEvents;
use platform_core::{NativeBehaviorState, TileTriggerIntent};

pub(in crate::native_runner) type ModulationUpdates = Vec<(usize, Vec<TileTriggerIntent>)>;

impl NativeRunner {
    /// Steps every due layer into `layer_ticks` one step time at a time, earliest first, as the
    /// pulses would one at a time. Before each, the layers due there, and in a catch-up of several
    /// step times or `pulses` on the internal clock, every layer, land what their queues hold
    /// before it, each place in its own round between the step times; then the due layers land
    /// their waiting drains before any of them steps, so a drain reaching another layer's keys
    /// ends them before that layer strikes them again. In a catch-up the clock pulses before each
    /// step time, and at the end every pulse left, close as one at a time: a step time's
    /// modulation lands after what lands by the end of its pulse. Otherwise a step time's
    /// modulation lands before the next, and the last one's intents are returned for runtime
    /// modulation.
    pub(super) fn advance_layers(
        &mut self,
        layer_ticks: &mut [LayerTicks],
        pulses: u32,
    ) -> Result<ModulationUpdates, String> {
        // A pool whose clock starts in this read starts at its first pulse, as one pulse at a
        // time would, so the turns falling inside the read play.
        let first_pulse = self.swung_pulse_at(self.first_clock_pulse(pulses));
        for index in 0..layer_ticks.len() {
            self.start_arp_clocks(index, first_pulse * POSITIONS_PER_PULSE);
        }
        let mut modulation_updates = Vec::new();
        let several = pulses > 1 || self.catches_up_several_step_times(layer_ticks.len());
        self.transport.catching_up = several;
        let external = self.transport.sync_source == SyncSource::External;
        let mut earlier = None;
        // The clock pulse the last step time played at, and before it the last one closed.
        let mut stepped_at = None;
        let mut closed = self.first_clock_pulse(pulses).checked_sub(1);
        while let Some(rest) = (0..layer_ticks.len())
            .filter_map(|index| self.rest_after_next_step(index))
            .max()
        {
            let step_time = self.step_time(rest);
            let now = self.clock_pulse_of_step(step_time, pulses);
            if several && closed.is_none_or(|closed| closed + 1 < now) {
                let updates = std::mem::take(&mut modulation_updates);
                let pulses_to_close = (closed, now - 1);
                self.close_pulses(
                    pulses_to_close,
                    stepped_at,
                    updates,
                    layer_ticks,
                    &mut earlier,
                );
                closed = Some(now - 1);
            } else if !modulation_updates.is_empty() {
                self.apply_step_modulation(std::mem::take(&mut modulation_updates));
            }
            let round = (2 * step_time * POSITIONS_PER_PULSE).max(earlier.map_or(0, |e| e + 2));
            let landing = if several && !external {
                LandingRounds::Between {
                    after: earlier,
                    before: round,
                }
            } else {
                LandingRounds::Before(round)
            };
            for (index, ticks) in layer_ticks.iter_mut().enumerate() {
                let due = self.rest_after_next_step(index) == Some(rest);
                if due || several && !external {
                    let limit = Self::step_landing_limit(step_time);
                    self.land_link_events(index, limit, landing, ticks);
                }
                if due {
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
            stepped_at = Some((now, round));
        }
        if several {
            let current = self.transport.current_ppqn_pulse;
            let updates = std::mem::take(&mut modulation_updates);
            let pulses_to_close = (closed, current);
            self.close_pulses(
                pulses_to_close,
                stepped_at,
                updates,
                layer_ticks,
                &mut earlier,
            );
        } else {
            // What lands by the pulse plays with the step time's step, as on a pulse that stepped
            // once.
            let landing = LandingRounds::With(earlier.unwrap_or(0));
            for (index, ticks) in layer_ticks.iter_mut().enumerate() {
                let limit = self.pulse_landing_limit(index, self.transport.current_ppqn_pulse);
                self.land_link_events(index, limit, landing, ticks);
            }
        }
        for index in 0..layer_ticks.len() {
            self.close_arp_windows(index);
        }
        Ok(modulation_updates)
    }

    /// In a catch-up, the clock pulses after `closed` up to `last` as one pulse at a time would
    /// end them: what
    /// every layer has waiting by the end of the pulse that played the last steps, `stepped`, then
    /// those steps' `updates`, so what lands later takes the drains and moves that modulation
    /// brings. On the internal clock each place then lands at its own time; on an external one,
    /// whose pulses land what they reached together, each later pulse lands what it reached, in
    /// a round of its own, and the stepped pulse with its steps.
    fn close_pulses(
        &mut self,
        (closed, last): (Option<u64>, u64),
        stepped: Option<(u64, u64)>,
        updates: ModulationUpdates,
        layer_ticks: &mut [LayerTicks],
        earlier: &mut Option<u64>,
    ) {
        let external = self.transport.sync_source == SyncSource::External;
        if let Some((pulse, round)) = stepped {
            let landing = if external {
                LandingRounds::With(round)
            } else {
                LandingRounds::Between {
                    after: *earlier,
                    before: u64::MAX,
                }
            };
            self.land_by_pulse(pulse, landing, layer_ticks);
        }
        self.apply_step_modulation(updates);
        if !external {
            let landing = LandingRounds::Between {
                after: *earlier,
                before: u64::MAX,
            };
            self.land_by_pulse(last, landing, layer_ticks);
            return;
        }
        let first = match stepped {
            Some((pulse, _)) => pulse + 1,
            None => closed.map_or(0, |closed| closed + 1),
        };
        for pulse in first..=last {
            let round = (2 * self.swung_pulse_at(pulse) * POSITIONS_PER_PULSE + 1)
                .max(earlier.map_or(0, |e| e + 1));
            self.land_by_pulse(pulse, LandingRounds::With(round), layer_ticks);
            *earlier = Some(round);
        }
    }

    /// Lands what every layer has waiting by the end of clock pulse `pulse`, in `landing`.
    fn land_by_pulse(
        &mut self,
        pulse: u64,
        landing: LandingRounds,
        layer_ticks: &mut [LayerTicks],
    ) {
        for (index, ticks) in layer_ticks.iter_mut().enumerate() {
            let limit = self.pulse_landing_limit(index, pulse);
            self.land_link_events(index, limit, landing, ticks);
        }
    }

    /// The first clock pulse of this pulse step's `pulses`.
    fn first_clock_pulse(&self, pulses: u32) -> u64 {
        let current = self.transport.current_ppqn_pulse;
        current.saturating_sub(u64::from(pulses.max(1)) - 1)
    }

    /// The first of this pulse step's `pulses` clock pulses whose swung pulse reaches `stepped`.
    fn clock_pulse_of_step(&self, stepped: u64, pulses: u32) -> u64 {
        let current = self.transport.current_ppqn_pulse;
        (self.first_clock_pulse(pulses)..current)
            .find(|pulse| self.swung_pulse_at(*pulse) >= stepped)
            .unwrap_or(current)
    }

    /// Whether the due steps of the first `layers` layers fall at more than one step time.
    fn catches_up_several_step_times(&self, layers: usize) -> bool {
        let mut first = None;
        for index in 0..layers {
            let step = self.step_pulses_for_layer(index);
            let Some(rest) = self.transport.layer_pulse_accumulators[index].checked_sub(step)
            else {
                continue;
            };
            if rest >= step || first.is_some_and(|first| first != rest) {
                return true;
            }
            first = Some(rest);
        }
        false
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

    /// Before a due step of layer `index`, `rest` pulses ago, once its queue landed: its engine
    /// takes its Link and sound, and the drain waiting for the step lands, in step time `round`.
    fn drain_before_step(&mut self, index: usize, rest: u32, round: u64, ticks: &mut LayerTicks) {
        // The selected layer's engine follows every edit at once; another one takes its Link and
        // sound at its own steps.
        if index != self.active_layer_index && !self.inactive_layer_is_idle(index) {
            let profile = self.interpretation_profile_for_layer(index);
            let mapping = self.mapping_config_for_layer(index);
            let engine = &mut self.layers[index].engine;
            engine.set_global_sound(self.global_sound.clone());
            engine.set_interpretation_profile(profile);
            engine.set_mapping_config(mapping);
        }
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
        let (events, intents) =
            if index != self.active_layer_index && self.inactive_layer_is_idle(index) {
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

    /// One step of layer `index`: a drain waiting for it lands first, so the step plays what is
    /// lit after it, then the engine steps, and the releases its queue still holds and the step's
    /// own notes go together through its Arp, which then plays its turns due at the step. Returns
    /// them with the step's intents for runtime modulation.
    pub(in crate::native_runner) fn layer_step(
        &mut self,
        index: usize,
        transpose_offset: i8,
    ) -> Result<(RoutedMusicalEvents, Vec<TileTriggerIntent>), String> {
        let mut events = self.take_layer_drain(index);
        let flushed = self.flush_link_events(index);
        let mut rng = self.probability_rng(index);
        let bpm = self.clock_bpm() as f32;
        let layer = &mut self.layers[index];
        let (link, probability_map) = (&layer.link, &layer.trigger_probability_map);
        let tick = layer.engine.tick_filtered(bpm, |intent| {
            trigger_probability_allows(Some(link), Some(probability_map), &mut rng, intent)
        })?;
        self.store_probability_rng(index, rng);
        self.count_layer_step(index);
        let span = self.layer_step_span(index);
        let mut landed = self.route_events_before_arp(
            index,
            LinkRoutingInput {
                events: tick.events,
                event_intents: &tick.event_intents,
                transpose_offset,
            },
            span,
        )?;
        landed.keys.splice(0..0, flushed);
        events.extend(self.play_through_arp(index, landed, span.map(StepSpan::start)));
        events.extend(self.play_live_tiles(index, &tick.live_tiles, span));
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

    fn idle_layer_step(&mut self, index: usize) -> RoutedMusicalEvents {
        let mut events = self.take_layer_drain(index);
        let landed = RoutedMusicalEvents {
            keys: self.flush_link_events(index),
            ..RoutedMusicalEvents::default()
        };
        self.layers[index].engine.advance_interpretation_tick();
        self.count_layer_step(index);
        let at = self.layer_step_span(index).map(StepSpan::start);
        events.extend(self.play_through_arp(index, landed, at));
        events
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
        self.transport.step_modulation = true;
        for (index, mapped_intents) in modulation_updates {
            self.apply_runtime_modulation(&mapped_intents, index);
        }
        self.transport.step_modulation = false;
    }
}
