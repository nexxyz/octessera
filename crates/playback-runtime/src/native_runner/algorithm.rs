use super::modulation::RoutedMusicalEvents;
use super::trigger_probability::trigger_probability_allows;
use super::{
    NativeRunner, RuntimeTransportState, ScanMode, SyncSource, TransportFlash, GRID_HEIGHT,
};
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
        let bpm = self.clock_bpm() as f32;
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
        layer.engine.on_input_with_events(input, bpm)
    }

    pub(super) fn advance_algorithm(&mut self, pulses: u32) -> Result<RoutedMusicalEvents, String> {
        if pulses == 0 || self.transport.transport != RuntimeTransportState::Playing {
            return Ok(RoutedMusicalEvents::default());
        }

        self.advance_transport_indicators(pulses);
        self.advance_global_lfo_audio(pulses)?;
        let swung_pulses = self.consume_swung_pulses();
        self.accumulate_layer_pulses(swung_pulses);
        self.apply_due_rate_resyncs(pulses);
        self.advance_due_layer_ticks(pulses)
    }

    /// Steps the due layers over the `pulses` this pulse step plays.
    pub(super) fn advance_due_layer_ticks(
        &mut self,
        pulses: u32,
    ) -> Result<RoutedMusicalEvents, String> {
        let mut layer_ticks = std::mem::take(&mut self.transport.layer_tick_buffers);
        layer_ticks.resize_with(self.layers.len(), Vec::new);
        layer_ticks.iter_mut().for_each(Vec::clear);
        self.transport.advancing_layers = true;
        let advanced = self.advance_layers(&mut layer_ticks, pulses);
        (self.transport.advancing_layers, self.transport.catching_up) = (false, false);
        // Every layer's step modulation lands after all the layers stepped, in layer order, so
        // the selected layer modulates exactly as the others do.
        self.apply_step_modulation(advanced?);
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
        Ok(events)
    }

    /// Starts every layer `primed_at_play` with its first step due.
    pub(super) fn prime_layer_origins(&mut self) {
        for index in 0..self.layers.len() {
            if self.layer_primed_at_play(index) {
                let step_pulses = self.step_pulses_for_layer(index);
                if let Some(accumulator) = self.transport.layer_pulse_accumulators.get_mut(index) {
                    *accumulator = step_pulses;
                }
            }
        }
        let swing_lead = self.consume_swung_pulses();
        if swing_lead > 0 {
            self.accumulate_layer_pulses(swing_lead);
        }
    }

    pub(super) fn layer_primed_at_play(&self, index: usize) -> bool {
        self.layers
            .get(index)
            .is_some_and(|layer| primed_at_play(layer.engine.behavior(), layer.link.scan_mode))
    }

    /// Layer `index` starts or stops being a layer Play primes, by a behavior pick or a Scan Mode
    /// edit, after being `primed_before`: its step count gains or gives back Play's first step,
    /// so its line runs with the layers that started that way at Play. Before an external Start's
    /// first clock that step has not played yet, so it is due or not instead; stopped, Play
    /// starts every layer over, so the line waits where it is.
    pub(super) fn follow_play_origin(&mut self, index: usize, primed_before: bool) {
        let primed = self.layer_primed_at_play(index);
        if primed == primed_before || self.transport.transport == RuntimeTransportState::Stopped {
            return;
        }
        if self.transport.awaiting_external_downbeat {
            let origin = if primed {
                self.step_pulses_for_layer(index)
            } else {
                0
            };
            if let Some(accumulator) = self.transport.layer_pulse_accumulators.get_mut(index) {
                *accumulator = origin;
            }
            return;
        }
        let (Some(layer), Some(tick)) = (
            self.layers.get_mut(index),
            self.transport.layer_ticks.get_mut(index),
        ) else {
            return;
        };
        *tick = match primed {
            true => tick.saturating_add(1),
            false => tick.saturating_sub(1),
        };
        layer
            .engine
            .set_interpretation_tick(usize::try_from(*tick).unwrap_or(usize::MAX));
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

    /// The layer's Build Step Rate, whether or not it scans.
    pub(super) fn layer_step_rate_pulses(&self, index: usize) -> u32 {
        self.transport
            .layer_algorithm_step_pulses
            .get(index)
            .copied()
            .unwrap_or(super::DEFAULT_ALGORITHM_STEP_RED)
    }

    /// Sets the layer's Build Step Rate; true when it changed.
    pub(super) fn set_layer_step_rate_pulses(&mut self, index: usize, pulses: u32) -> bool {
        match self.transport.layer_algorithm_step_pulses.get_mut(index) {
            Some(step) if *step != pulses => {
                *step = pulses;
                true
            }
            _ => false,
        }
    }

    fn advance_transport_indicators(&mut self, pulses: u32) {
        let now = self.display.transients.now();
        self.display.transients.advance(now);
        let previous_pulse = self
            .transport
            .current_ppqn_pulse
            .saturating_sub(u64::from(pulses));
        let current_pulse = self.transport.current_ppqn_pulse;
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

    /// A layer whose step length changed since its last pulses lines up with the clock first, so
    /// its next step lands on the next multiple of the new length counted from Play.
    fn accumulate_layer_pulses(&mut self, pulses: u32) {
        if self.transport.layer_pulse_accumulators.len() < GRID_HEIGHT {
            self.transport
                .layer_pulse_accumulators
                .resize(GRID_HEIGHT, 0);
        }
        let before = self
            .transport
            .swung_ppqn_pulse
            .saturating_sub(u64::from(pulses));
        for layer in 0..GRID_HEIGHT {
            let step = self.step_pulses_for_layer(layer).max(1);
            let counted = std::mem::replace(&mut self.transport.layer_counted_steps[layer], step);
            let accumulator = &mut self.transport.layer_pulse_accumulators[layer];
            if counted != 0 && counted != step {
                *accumulator = (before % u64::from(step)) as u32;
            }
            *accumulator = accumulator.saturating_add(pulses);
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
    /// before the applied swing's beat when it falls earlier, as in a read of several pulses that
    /// crossed that beat.
    pub(super) fn swing_at(&self, position: u64) -> Swing {
        self.swing_at_pulse(position / super::link_step_span::POSITIONS_PER_PULSE)
    }

    /// The swing clock pulse `pulse` runs on, as `swing_at` tells.
    pub(super) fn swing_at_pulse(&self, pulse: u64) -> Swing {
        let (beat, before) = self.transport.swing_before;
        if pulse < beat {
            before
        } else {
            self.transport.applied_swing
        }
    }

    /// The swung pulse the layers step to at clock pulse `pulse`.
    fn swung_pulse_at(&self, pulse: u64) -> u64 {
        let swing = self.swing_at_pulse(pulse);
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

/// Loopers, every pattern behavior and a scanning Sequencer play their first step at Play, not one
/// step later. A pattern's first step plays the grid shown at Play: scanned, its first column;
/// not scanned, no change, so its first change lands on the next step as on any other layer.
pub(super) fn primed_at_play(behavior: platform_core::NativeBehavior, scan_mode: ScanMode) -> bool {
    behavior == platform_core::NativeBehavior::Looper
        || behavior.is_pattern()
        || scan_mode == ScanMode::Scanning
            && behavior.play_style() == platform_core::PlayStyle::GridSequencer
}

/// One layer's steps and landings in a pulse step.
pub(super) type LayerTicks = Vec<LayerTick>;

fn crossed_ppqn_boundary(previous: u64, current: u64, boundary: u64) -> bool {
    boundary > 0 && current >= boundary && previous / boundary != current / boundary
}
