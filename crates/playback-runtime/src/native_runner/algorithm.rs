use super::modulation::RoutedMusicalEvents;
use super::trigger_probability::trigger_probability_allows;
use super::{NativeRunner, RuntimeTransportState, SyncSource, TransportFlash};
use crate::pulse_stage_profile::PulseStage;
use crate::timing_units::{BAR_PULSES, BEAT_PULSES};
use platform_core::{DeviceInput, StepPhase};
use swing::Swing;

pub(super) use super::link_routing::LinkRoutingInput;

mod layer_clocks;
mod layer_steps;
pub(super) mod swing;
mod tick_groups;
pub(super) use layer_clocks::{DueSteps, LayerClock, LayerClocks};
pub(super) use tick_groups::{LandingRounds, LayerTick, OrderedTick, TickPhase};

impl NativeRunner {
    pub(super) fn active_engine_input_result(
        &mut self,
        input: DeviceInput,
    ) -> Result<platform_core::NativeInputResult, String> {
        self.layer_engine_input_result(self.active_layer_index, input, None)
    }

    /// Sends `input` to the engine of `layer_index`, active or not, playing or not; a press at
    /// `press_intensity`, None for a finger's.
    pub(super) fn layer_engine_input_result(
        &mut self,
        layer_index: usize,
        input: DeviceInput,
        press_intensity: Option<u8>,
    ) -> Result<platform_core::NativeInputResult, String> {
        let phase = self.layer_step_phase(layer_index);
        let layer = self
            .layers
            .get_mut(layer_index)
            .ok_or_else(|| format!("layer {} has no engine", layer_index + 1))?;
        layer.engine.set_step_phase(phase);
        Ok(layer.engine.on_input_result(input, press_intensity))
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
        self.count_swung_pulses(swung_pulses);
        self.advance_due_layer_ticks()
    }

    /// Steps the due layers over the pulse this pulse step plays.
    pub(super) fn advance_due_layer_ticks(&mut self) -> Result<RoutedMusicalEvents, String> {
        crate::pulse_stage_profile::lap(PulseStage::Clock);
        self.listen_to_the_sound();
        let mut layer_ticks = std::mem::take(&mut self.transport.layer_tick_buffers);
        layer_ticks.resize_with(self.layers.len(), Vec::new);
        layer_ticks.iter_mut().for_each(Vec::clear);
        self.transport.advancing_layers = true;
        let advanced = self.advance_layers(&mut layer_ticks);
        self.transport.advancing_layers = false;
        advanced?;
        // Before the ticks group, so one that sounds nothing takes no place in time.
        for tick in layer_ticks.iter_mut().flatten() {
            self.land_keys(&mut tick.events.keys);
        }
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

    /// Where `index`'s behavior is inside its current step: in which half while its steps go on.
    pub(super) fn layer_step_phase(&self, index: usize) -> StepPhase {
        if self.transport.transport != RuntimeTransportState::Playing {
            return StepPhase::Stopped;
        }
        match self.since_behavior_step(index) {
            None => StepPhase::Paused,
            Some((elapsed, step)) if elapsed * 2 < step => StepPhase::FirstHalf,
            Some(_) => StepPhase::SecondHalf,
        }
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

    pub(super) fn swing(&self) -> Swing {
        let (a, b) = self.clock_swing();
        Swing::new(a, b)
    }

    /// After a rewind: the layers' steps on pulse 0 are due, under swing with those the first pulse
    /// brings along.
    pub(super) fn reach_the_downbeat(&mut self) {
        self.consume_swung_pulses();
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

    /// How long after this pulse step's stamp a layer step sounds that fell `rest` warped
    /// pulses ago.
    pub(super) fn swing_offset_nanos(&self, rest: u32) -> u64 {
        let swing = self.transport.applied_swing;
        if swing.is_straight() {
            return 0;
        }
        let warped = self
            .transport
            .swung_ppqn_pulse
            .saturating_sub(u64::from(rest));
        swing.offset_nanos(warped, self.transport.current_ppqn_pulse, self.clock_bpm())
    }
}

/// One layer's steps and landings in a pulse step.
pub(super) type LayerTicks = Vec<LayerTick>;

fn crossed_ppqn_boundary(previous: u64, current: u64, boundary: u64) -> bool {
    boundary > 0 && current >= boundary && previous / boundary != current / boundary
}
