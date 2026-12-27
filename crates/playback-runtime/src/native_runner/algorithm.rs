use super::modulation::RoutedMusicalEvents;
use super::trigger_probability::trigger_probability_allows;
use super::{
    NativeRunner, RuntimeTransportState, ScanMode, SyncSource, TransportFlash, GRID_HEIGHT,
};
use crate::pulse_stage_profile::PulseStage;
use crate::timing_units::{BAR_PULSES, BEAT_PULSES};
use platform_core::{DeviceInput, StepPhase};
use swing::Swing;

pub(super) use super::link_routing::LinkRoutingInput;

mod layer_steps;
pub(super) mod swing;
mod tick_groups;
pub(super) use tick_groups::{LandingRounds, LayerTick, OrderedTick, TickPhase};

impl NativeRunner {
    pub(super) fn active_engine_input_result(
        &mut self,
        input: DeviceInput,
    ) -> Result<platform_core::NativeInputResult, String> {
        self.layer_engine_input_result(self.active_layer_index, input)
    }

    /// Sends `input` to the engine of `layer_index`, active or not, playing or not.
    pub(super) fn layer_engine_input_result(
        &mut self,
        layer_index: usize,
        input: DeviceInput,
    ) -> Result<platform_core::NativeInputResult, String> {
        let phase = self.layer_step_phase(layer_index);
        // Another layer's engine takes its Link at its own steps; a press on it takes it now.
        let link_setup = (layer_index != self.active_layer_index).then(|| {
            (
                self.interpretation_profile_for_layer(layer_index),
                self.mapping_config_for_layer(layer_index),
            )
        });
        let layer = self
            .layers
            .get_mut(layer_index)
            .ok_or_else(|| format!("layer {} has no engine", layer_index + 1))?;
        if let Some((profile, mapping)) = link_setup {
            layer.engine.set_interpretation_profile(profile);
            layer.engine.set_mapping_config(mapping);
        }
        layer.engine.set_step_phase(phase);
        layer.engine.on_input_result(input)
    }

    /// Plays the clock pulse just counted into `current_ppqn_pulse`.
    pub(super) fn advance_algorithm(&mut self) -> Result<RoutedMusicalEvents, String> {
        crate::pulse_stage_profile::lap(PulseStage::Clock);
        if self.transport.transport != RuntimeTransportState::Playing {
            return Ok(RoutedMusicalEvents::default());
        }
        self.advance_global_lfo_audio()?;
        crate::pulse_stage_profile::lap(PulseStage::Modulation);
        let swung_pulses = self.consume_swung_pulses();
        self.accumulate_layer_pulses(swung_pulses);
        self.advance_due_layer_ticks()
    }

    /// Steps the due layers over the pulse this pulse step plays.
    pub(super) fn advance_due_layer_ticks(&mut self) -> Result<RoutedMusicalEvents, String> {
        crate::pulse_stage_profile::lap(PulseStage::Clock);
        let mut layer_ticks = std::mem::take(&mut self.transport.layer_tick_buffers);
        layer_ticks.resize_with(self.layers.len(), Vec::new);
        layer_ticks.iter_mut().for_each(Vec::clear);
        self.transport.advancing_layers = true;
        let advanced = self.advance_layers(&mut layer_ticks);
        self.transport.advancing_layers = false;
        advanced?;
        let mut events = RoutedMusicalEvents::default();
        tick_groups::group_layer_ticks(
            &mut layer_ticks,
            &mut self.transport.tick_order_buffer,
            &mut events,
            &mut self.transport.swung_events,
        );
        self.transport.layer_tick_buffers = layer_ticks;
        if !events.is_empty() || !self.transport.swung_events.is_empty() {
            let now = self.display.transients.now();
            self.display.transients.trigger_event_dot(now);
        }
        crate::pulse_stage_profile::lap(PulseStage::Link);
        Ok(events)
    }

    /// Starts every layer with its first step due: step n falls n step lengths after Play.
    pub(super) fn prime_layer_origins(&mut self) {
        for index in 0..self.layers.len() {
            self.transport.layer_pulse_accumulators[index] = self.step_pulses_for_layer(index);
        }
        let swing_lead = self.consume_swung_pulses();
        if swing_lead > 0 {
            self.accumulate_layer_pulses(swing_lead);
        }
    }

    /// Counts layer `index`'s steps as if it had run with its present step length since Play, or
    /// since the bar it started over on, and puts its next step on that grid. Before an external
    /// Start's first clock no step has played yet; stopped, Play starts every layer over.
    pub(super) fn count_layer_steps(&mut self, index: usize) {
        if self.transport.transport == RuntimeTransportState::Stopped {
            return;
        }
        let step = self.step_pulses_for_layer(index).max(1);
        let transport = &mut self.transport;
        if transport.awaiting_external_downbeat {
            transport.layer_pulse_accumulators[index] = step;
            return;
        }
        let played = transport
            .swung_ppqn_pulse
            .saturating_sub(transport.layer_origins[index])
            .saturating_sub(u64::from(transport.unstepped_pulses));
        transport.layer_ticks[index] = played / u64::from(step) + 1;
        transport.layer_pulse_accumulators[index] =
            (played % u64::from(step)) as u32 + transport.unstepped_pulses;
        transport.layer_counted_steps[index] = step;
    }

    /// Where `index` is inside its current step: in which half while playing, else stopped.
    pub(super) fn layer_step_phase(&self, index: usize) -> StepPhase {
        if self.transport.transport != RuntimeTransportState::Playing {
            return StepPhase::Stopped;
        }
        let elapsed = self
            .transport
            .layer_pulse_accumulators
            .get(index)
            .copied()
            .unwrap_or(0);
        if elapsed.saturating_mul(2) < self.step_pulses_for_layer(index) {
            StepPhase::FirstHalf
        } else {
            StepPhase::SecondHalf
        }
    }

    pub(super) fn step_pulses_for_layer(&self, index: usize) -> u32 {
        if let Some(layer) = self.layers.get(index).map(|layer| &layer.link) {
            if layer.scan_mode == ScanMode::Scanning {
                return crate::timing_units::note_unit_to_pulses(&layer.scan_unit);
            }
        }
        self.layer_step_rate_pulses(index)
    }

    /// The Build Step Rate the layer plays at, or would if it did not scan.
    pub(super) fn layer_step_rate_pulses(&self, index: usize) -> u32 {
        self.transport
            .layer_algorithm_step_pulses
            .get(index)
            .copied()
            .unwrap_or(super::DEFAULT_ALGORITHM_STEP_RED)
    }

    /// Flashes the beat or bar the coming `pulses` cross, once for the read: one display instant
    /// shows them all.
    pub(super) fn advance_transport_indicators(&mut self, pulses: u32) {
        let now = self.display.transients.now();
        self.display.transients.advance(now);
        let previous_pulse = self.transport.current_ppqn_pulse;
        let current_pulse = previous_pulse.saturating_add(u64::from(pulses));
        if crossed_ppqn_boundary(previous_pulse, current_pulse, BAR_PULSES) {
            self.display
                .transients
                .trigger_transport_flash(TransportFlash::Measure, now);
        } else if crossed_ppqn_boundary(previous_pulse, current_pulse, BEAT_PULSES) {
            self.display
                .transients
                .trigger_transport_flash(TransportFlash::Beat, now);
        }
    }

    /// A layer whose step length changed since its last pulses counts its steps anew, so its next
    /// step lands on the next multiple of the new length. Its scan line goes on from where it is.
    fn accumulate_layer_pulses(&mut self, pulses: u32) {
        if self.transport.layer_pulse_accumulators.len() < GRID_HEIGHT {
            self.transport
                .layer_pulse_accumulators
                .resize(GRID_HEIGHT, 0);
        }
        self.transport.unstepped_pulses = pulses;
        for layer in 0..GRID_HEIGHT {
            let step = self.step_pulses_for_layer(layer).max(1);
            let counted = std::mem::replace(&mut self.transport.layer_counted_steps[layer], step);
            if counted != 0 && counted != step {
                self.count_layer_steps(layer);
            } else {
                let accumulator = &mut self.transport.layer_pulse_accumulators[layer];
                *accumulator = accumulator.saturating_add(pulses);
            }
        }
    }

    pub(super) fn swing(&self) -> Swing {
        let (a, b) = self.clock_swing();
        Swing::new(a, b)
    }

    /// A swing change waits for the next beat: within a beat every ratio emits the same steps, so
    /// switching only where nothing of the coming beat has been emitted keeps each step once.
    fn consume_swung_pulses(&mut self) -> u32 {
        let current = self.transport.current_ppqn_pulse;
        if current / BEAT_PULSES > self.transport.swung_ppqn_pulse / BEAT_PULSES {
            let beat = current / BEAT_PULSES * BEAT_PULSES;
            self.transport.swing_before = (beat, self.transport.applied_swing);
            self.transport.applied_swing = self.swing();
        }
        let target = self.swung_pulse_at(current);
        let swung = target.saturating_sub(self.transport.swung_ppqn_pulse);
        self.transport.swung_ppqn_pulse = self.transport.swung_ppqn_pulse.max(target);
        swung.min(u64::from(u32::MAX)) as u32
    }

    /// The swing warped position `position`, in `1 / POSITIONS_PER_PULSE` pulse, runs on: the one
    /// before the applied swing's beat when it falls earlier.
    pub(super) fn swing_at(&self, position: u64) -> Swing {
        let (beat, before) = self.transport.swing_before;
        if position < beat * super::link_step_span::POSITIONS_PER_PULSE {
            before
        } else {
            self.transport.applied_swing
        }
    }

    /// The swung pulse the layers step to at clock pulse `pulse`.
    fn swung_pulse_at(&self, pulse: u64) -> u64 {
        let swing = self.transport.applied_swing;
        if swing.is_straight() {
            pulse
        } else if self.transport.sync_source == SyncSource::External {
            swing.reached_warped_pulse(pulse)
        } else {
            swing.warped_pulse(pulse)
        }
    }

    /// How long after this pulse step's stamp a layer step sounds whose accumulator now holds
    /// `accumulator` warped pulses.
    fn swing_offset_nanos(&self, accumulator: u32) -> u64 {
        let swing = self.transport.applied_swing;
        if swing.is_straight() {
            return 0;
        }
        let warped = self
            .transport
            .swung_ppqn_pulse
            .saturating_sub(u64::from(accumulator));
        swing.offset_nanos(warped, self.transport.current_ppqn_pulse, self.clock_bpm())
    }
}

/// One layer's steps and landings in a pulse step.
pub(super) type LayerTicks = Vec<LayerTick>;

fn crossed_ppqn_boundary(previous: u64, current: u64, boundary: u64) -> bool {
    boundary > 0 && current >= boundary && previous / boundary != current / boundary
}
