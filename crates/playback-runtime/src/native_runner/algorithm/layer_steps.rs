use super::{trigger_probability_allows, LayerTicks, LinkRoutingInput, NativeRunner, ScanMode};
use crate::native_runner::link_step_span::StepOffset;
use crate::native_runner::RoutedMusicalEvents;
use platform_core::{NativeBehaviorState, TileTriggerIntent};

pub(in crate::native_runner) type ModulationUpdates = Vec<(usize, Vec<TileTriggerIntent>)>;

impl NativeRunner {
    /// Steps every due layer into `layer_ticks`, the selected layer first, and returns each
    /// step's intents for runtime modulation.
    pub(super) fn advance_layers(
        &mut self,
        layer_ticks: &mut [LayerTicks],
    ) -> Result<ModulationUpdates, String> {
        let mut modulation_updates = Vec::new();
        let active = self.active_layer_index;
        let others = (0..layer_ticks.len()).filter(|index| *index != active);
        for index in std::iter::once(active).chain(others) {
            if let Some(ticks) = layer_ticks.get_mut(index) {
                self.advance_layer(index, ticks, &mut modulation_updates)?;
            }
        }
        Ok(modulation_updates)
    }

    fn advance_layer(
        &mut self,
        index: usize,
        ticks: &mut LayerTicks,
        modulation_updates: &mut ModulationUpdates,
    ) -> Result<(), String> {
        let step_pulses = self.step_pulses_for_layer(index);
        if self.transport.layer_pulse_accumulators[index] >= step_pulses {
            self.step_layer(index, ticks, modulation_updates)?;
        }
        self.land_link_events(index, self.pulse_landing_limit(index), ticks);
        Ok(())
    }

    /// Plays each step layer `index` has due, after what its queue holds before that step; a
    /// step's modulation lands before the layer's next step in the same pulse step, the last
    /// one's with the other layers'.
    fn step_layer(
        &mut self,
        index: usize,
        ticks: &mut LayerTicks,
        modulation_updates: &mut ModulationUpdates,
    ) -> Result<(), String> {
        let step_pulses = self.step_pulses_for_layer(index);
        // The selected layer's engine follows every edit at once; another one takes its Link and
        // sound at its own steps.
        let idle = index != self.active_layer_index && self.inactive_layer_is_idle(index);
        if !idle && index != self.active_layer_index {
            let profile = self.interpretation_profile_for_layer(index);
            let mapping = self.mapping_config_for_layer(index);
            let engine = &mut self.layers[index].engine;
            engine.set_global_sound(self.global_sound.clone());
            engine.set_interpretation_profile(profile);
            engine.set_mapping_config(mapping);
        }
        let transpose_offset = self.play_transpose_offset_for_layer(index);
        let mut earlier = None;
        while self.transport.layer_pulse_accumulators[index] >= step_pulses {
            if let Some(earlier) = earlier.take() {
                self.apply_step_modulation(vec![earlier]);
            }
            self.transport.layer_pulse_accumulators[index] -= step_pulses;
            let step_start = self
                .transport
                .swung_ppqn_pulse
                .saturating_sub(u64::from(self.transport.layer_pulse_accumulators[index]));
            let before_step = Self::step_landing_limit(step_start);
            self.land_link_events(index, before_step, ticks);
            let offset = self.swing_offset_nanos(self.transport.layer_pulse_accumulators[index]);
            let (events, intents) = if idle {
                (self.idle_layer_step(index), Vec::new())
            } else {
                self.layer_step(index, transpose_offset)?
            };
            ticks.push((offset, events));
            earlier = Some((index, intents));
        }
        modulation_updates.extend(earlier);
        Ok(())
    }

    /// One step of layer `index`: a drain waiting for it lands first, so the step plays what is
    /// lit after it, with the releases its queue still holds, then the engine steps, then its Arp
    /// turns due now and the step's own notes follow, together through its Arp. Returns them with
    /// the step's intents for runtime modulation.
    pub(in crate::native_runner) fn layer_step(
        &mut self,
        index: usize,
        transpose_offset: i8,
    ) -> Result<(RoutedMusicalEvents, Vec<TileTriggerIntent>), String> {
        let mut events = self.take_layer_drain(index);
        events.keys.extend(self.flush_link_events(index));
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
        let turns = self.take_due_arp_turns(index, span);
        let landed = self.route_events_before_arp(
            index,
            LinkRoutingInput {
                events: tick.events,
                event_intents: &tick.event_intents,
                transpose_offset,
            },
            span,
        )?;
        events.extend(self.play_through_arp(index, landed, turns, StepOffset::default()));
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
        events.keys.extend(self.flush_link_events(index));
        self.layers[index].engine.advance_interpretation_tick();
        self.count_layer_step(index);
        let turns = self.take_due_arp_turns(index, self.layer_step_span(index));
        let landed = RoutedMusicalEvents::default();
        events.extend(self.play_through_arp(index, landed, turns, StepOffset::default()));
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
