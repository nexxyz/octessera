use super::{trigger_probability_allows, LayerTicks, LinkRoutingInput, NativeRunner, ScanMode};
use crate::native_runner::link_step_span::StepSpan;
use crate::native_runner::RoutedMusicalEvents;
use platform_core::{NativeBehaviorState, TileTriggerIntent};

pub(in crate::native_runner) type ModulationUpdates = Vec<(usize, Vec<TileTriggerIntent>)>;

impl NativeRunner {
    /// Steps every due layer into `layer_ticks` one step time at a time, earliest first, as the
    /// pulses would one at a time: before each later one, every other layer lands what its queue
    /// holds before it; at each, every layer due there lands its waiting drain before any of them
    /// steps in layer order, so a drain that reaches another layer's keys ends them
    /// before that layer strikes them again at the step they share. A step time's modulation
    /// lands before the next one; the last one's intents are returned for runtime modulation.
    pub(super) fn advance_layers(
        &mut self,
        layer_ticks: &mut [LayerTicks],
    ) -> Result<ModulationUpdates, String> {
        for index in 0..layer_ticks.len() {
            self.start_arp_clocks(index);
        }
        let mut modulation_updates = Vec::new();
        let mut round = 0;
        while let Some(rest) = (0..layer_ticks.len())
            .filter_map(|index| self.rest_after_next_step(index))
            .max()
        {
            if !modulation_updates.is_empty() {
                self.apply_step_modulation(std::mem::take(&mut modulation_updates));
            }
            for (index, ticks) in layer_ticks.iter_mut().enumerate() {
                if self.rest_after_next_step(index) == Some(rest) {
                    self.drain_before_step(index, rest, round, ticks);
                } else if round > 0 {
                    self.land_before_step_time(index, rest, round - 1, ticks);
                }
            }
            for (index, ticks) in layer_ticks.iter_mut().enumerate() {
                if self.rest_after_next_step(index) == Some(rest) {
                    let intents = self.step_layer(index, round, ticks)?;
                    modulation_updates.push((index, intents));
                }
            }
            round += 2;
        }
        // What lands by the pulse plays with the last step time's ticks, as on a pulse that
        // stepped once.
        let last_round = round.saturating_sub(2);
        for (index, ticks) in layer_ticks.iter_mut().enumerate() {
            self.land_link_events(index, self.pulse_landing_limit(index), last_round, ticks);
            self.close_arp_windows(index);
        }
        Ok(modulation_updates)
    }

    /// How many pulses ago layer `index`'s next step fell, if it is due.
    fn rest_after_next_step(&self, index: usize) -> Option<u32> {
        self.transport.layer_pulse_accumulators[index]
            .checked_sub(self.step_pulses_for_layer(index))
    }

    /// Before a later step time, `rest` pulses ago, at which layer `index` does not step: what its
    /// queue holds before it lands in `round`, between the earlier step time's ticks and this
    /// one's, as on the pulses between them one at a time.
    fn land_before_step_time(
        &mut self,
        index: usize,
        rest: u32,
        round: usize,
        ticks: &mut LayerTicks,
    ) {
        let step_time = self
            .transport
            .swung_ppqn_pulse
            .saturating_sub(u64::from(rest));
        self.land_link_events(index, Self::step_landing_limit(step_time), round, ticks);
    }

    /// Before a due step of layer `index`, `rest` pulses ago: what its queue holds before that
    /// step lands, its engine takes its Link and sound, and the drain waiting for the step lands,
    /// each in step time `round`.
    fn drain_before_step(&mut self, index: usize, rest: u32, round: usize, ticks: &mut LayerTicks) {
        let step_start = self
            .transport
            .swung_ppqn_pulse
            .saturating_sub(u64::from(rest));
        self.land_link_events(index, Self::step_landing_limit(step_start), round, ticks);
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
        let drained = self.take_layer_drain(index);
        if !drained.is_empty() {
            ticks.push((self.swing_offset_nanos(rest), round, drained));
        }
    }

    /// Plays the next due step of layer `index`, after what its queue holds before that step,
    /// in step time `round`. Returns the step's intents for runtime modulation.
    fn step_layer(
        &mut self,
        index: usize,
        round: usize,
        ticks: &mut LayerTicks,
    ) -> Result<Vec<TileTriggerIntent>, String> {
        self.transport.layer_pulse_accumulators[index] -= self.step_pulses_for_layer(index);
        let rest = self.transport.layer_pulse_accumulators[index];
        let step_start = self
            .transport
            .swung_ppqn_pulse
            .saturating_sub(u64::from(rest));
        self.land_link_events(index, Self::step_landing_limit(step_start), round, ticks);
        let offset = self.swing_offset_nanos(rest);
        let (events, intents) =
            if index != self.active_layer_index && self.inactive_layer_is_idle(index) {
                (self.idle_layer_step(index), Vec::new())
            } else {
                let transpose_offset = self.play_transpose_offset_for_layer(index);
                self.layer_step(index, transpose_offset)?
            };
        ticks.push((offset, round, events));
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
