use super::super::dsp_config::DspRuntimeConfig;
use super::super::fx_param::{FxParamId, FxParamMutation};
use super::super::fx_param_glide::fx_param_glide_frames;
use super::super::scalar_param::{
    SampleBankParamId, SampleSlotField, ScalarMutation, SynthParamId, VoiceParam,
};
use super::instrument_param_glide::InstrumentGlideParam as Glide;
use super::*;

mod drum_param_control;
mod fm_param_control;
mod pluck_param_control;
mod vibrato_param_control;

impl SynthEngine {
    pub fn set_dsp_config(&mut self, config: DspRuntimeConfig) {
        if self.dsp_config.bus_idle_threshold != config.bus_idle_threshold {
            for chain in &mut self.bus_mix.chains {
                chain.reset_quiet();
            }
        }
        self.dsp_config = config;
    }

    pub fn set_master_volume(&mut self, volume_pct: f32) -> ScalarMutation {
        if self.routing_tree_rejects_control_mutation() {
            return ScalarMutation::Rejected;
        }
        let mut target = self.master_volume_target();
        let mutation = set_clamped_f32(&mut target, volume_pct, 0.0, 100.0, 100.0);
        if mutation == ScalarMutation::Changed {
            self.ramp_master_volume(target);
        }
        mutation
    }

    pub fn set_instrument_mixer(
        &mut self,
        instrument_slot: usize,
        volume_pct: Option<f32>,
        pan_pos: Option<usize>,
    ) -> ScalarMutation {
        if self.routing_tree_rejects_control_mutation() {
            return ScalarMutation::Rejected;
        }
        if instrument_slot >= INSTRUMENT_SLOT_COUNT {
            return ScalarMutation::Rejected;
        }
        let slot = instrument_slot;
        let mut mutation = ScalarMutation::Unchanged;
        if let Some(volume_pct) = volume_pct {
            let mut target = self.slot_volume_target(slot);
            let volume = set_clamped_f32(&mut target, volume_pct, 0.0, 100.0, 100.0);
            if volume == ScalarMutation::Changed {
                self.ramp_slot_volume(slot, target);
            }
            mutation = combine_mutation(mutation, volume);
        }
        if let Some(pan_pos) = pan_pos {
            let normalized_pan = pan_pos.min(self.pan_positions - 1);
            if self.slot_pan_pos[slot] != normalized_pan {
                self.slot_pan_pos[slot] = normalized_pan;
                self.ramp_slot_pan(slot, pan_gains(normalized_pan, self.pan_positions));
                mutation = combine_mutation(mutation, ScalarMutation::Changed);
            }
        }
        mutation
    }

    pub fn set_fx_bus_mixer(
        &mut self,
        bus_index: usize,
        pan_pos: Option<usize>,
        volume_pct: Option<f32>,
    ) -> ScalarMutation {
        if self.routing_tree_rejects_control_mutation() {
            return ScalarMutation::Rejected;
        }
        if bus_index >= self.bus_mix.pan_pos.len() {
            return ScalarMutation::Rejected;
        }
        let mut mutation = ScalarMutation::Unchanged;
        if let Some(pan_pos) = pan_pos {
            let normalized_pan = pan_pos.min(self.pan_positions - 1);
            if self.bus_mix.pan_pos[bus_index] != normalized_pan {
                self.bus_mix.pan_pos[bus_index] = normalized_pan;
                self.ramp_bus_pan(bus_index, pan_gains(normalized_pan, self.pan_positions));
                mutation = combine_mutation(mutation, ScalarMutation::Changed);
            }
        }
        if let Some(volume_pct) = volume_pct {
            let mut target = self.bus_volume_target(bus_index);
            let volume = set_clamped_f32(&mut target, volume_pct, 0.0, 100.0, 100.0);
            if volume == ScalarMutation::Changed {
                self.ramp_bus_volume(bus_index, target);
            }
            mutation = combine_mutation(mutation, volume);
        }
        mutation
    }

    pub fn set_voice_param(
        &mut self,
        instrument_slot: usize,
        param: VoiceParam,
        value: f32,
    ) -> ScalarMutation {
        match param {
            VoiceParam::Synth(id) => self.set_synth_param_typed(instrument_slot, id, value),
            VoiceParam::Fm(id) => self.set_fm_param_typed(instrument_slot, id, value),
            VoiceParam::Pluck(id) => self.set_pluck_param_typed(instrument_slot, id, value),
            VoiceParam::Drum { voice, param } => {
                self.set_drum_param_typed(instrument_slot, voice, param, value)
            }
            VoiceParam::SampleBank(id) => {
                self.set_sample_bank_param_typed(instrument_slot, id, value)
            }
            VoiceParam::Vibrato(id) => self.set_vibrato_param(instrument_slot, id, value),
            VoiceParam::GlideUnison(id) => self.set_glide_unison_param(instrument_slot, id, value),
        }
    }

    pub fn set_synth_param_typed(
        &mut self,
        instrument_slot: usize,
        id: SynthParamId,
        value: f32,
    ) -> ScalarMutation {
        if self.routing_tree_rejects_control_mutation() {
            return ScalarMutation::Rejected;
        }
        if instrument_slot >= INSTRUMENT_SLOT_COUNT {
            return ScalarMutation::Rejected;
        }
        let slot = instrument_slot;
        if self.slot_kind[slot] != InstrumentKind::Synth {
            return ScalarMutation::Rejected;
        }
        let mutation = {
            let synth = &mut self.instruments[slot];
            match id {
                SynthParamId::Osc1LevelPct => {
                    return self.glide_instrument_param(slot, Glide::Osc1Level, value)
                }
                SynthParamId::Osc1DetuneCents => {
                    return self.glide_instrument_param(slot, Glide::Osc1Detune, value)
                }
                SynthParamId::Osc1PulseWidthPct => {
                    return self.glide_instrument_param(slot, Glide::Osc1PulseWidth, value)
                }
                SynthParamId::Osc2LevelPct => {
                    return self.glide_instrument_param(slot, Glide::Osc2Level, value)
                }
                SynthParamId::Osc2DetuneCents => {
                    return self.glide_instrument_param(slot, Glide::Osc2Detune, value)
                }
                SynthParamId::Osc2PulseWidthPct => {
                    return self.glide_instrument_param(slot, Glide::Osc2PulseWidth, value)
                }
                SynthParamId::AmpGainPct => {
                    return self.glide_instrument_param(slot, Glide::AmpGain, value)
                }
                SynthParamId::AmpVelocitySensitivityPct => {
                    return self.glide_instrument_param(slot, Glide::AmpVelocitySensitivity, value)
                }
                SynthParamId::AmpEnvAttackMs => {
                    set_clamped_f32(&mut synth.amp_env.attack_ms, value, 0.0, 5000.0, 1.0)
                }
                SynthParamId::AmpEnvDecayMs => {
                    set_clamped_f32(&mut synth.amp_env.decay_ms, value, 0.0, 5000.0, 1.0)
                }
                SynthParamId::AmpEnvSustainPct => {
                    set_clamped_f32(&mut synth.amp_env.sustain_pct, value, 0.0, 100.0, 1.0)
                }
                SynthParamId::AmpEnvReleaseMs => {
                    set_clamped_f32(&mut synth.amp_env.release_ms, value, 0.0, 10000.0, 1.0)
                }
                SynthParamId::FilterCutoffHz => {
                    return self.glide_instrument_param(slot, Glide::FilterCutoff, value)
                }
                SynthParamId::FilterResonance => {
                    return self.glide_instrument_param(slot, Glide::FilterResonance, value)
                }
                SynthParamId::FilterEnvAmountPct => {
                    return self.glide_instrument_param(slot, Glide::FilterEnvAmount, value)
                }
                SynthParamId::FilterKeyTrackingPct => {
                    return self.glide_instrument_param(slot, Glide::FilterKeyTracking, value)
                }
                SynthParamId::FilterEnvAttackMs => {
                    set_clamped_f32(&mut synth.filter_env.attack_ms, value, 0.0, 5000.0, 1.0)
                }
                SynthParamId::FilterEnvDecayMs => {
                    set_clamped_f32(&mut synth.filter_env.decay_ms, value, 0.0, 5000.0, 1.0)
                }
                SynthParamId::FilterEnvSustainPct => {
                    set_clamped_f32(&mut synth.filter_env.sustain_pct, value, 0.0, 100.0, 1.0)
                }
                SynthParamId::FilterEnvReleaseMs => {
                    set_clamped_f32(&mut synth.filter_env.release_ms, value, 0.0, 10000.0, 1.0)
                }
            }
        };
        if mutation == ScalarMutation::Changed {
            self.refresh_synth_render_config(slot);
        }
        mutation
    }

    pub fn set_sample_bank_param_typed(
        &mut self,
        instrument_slot: usize,
        id: SampleBankParamId,
        value: f32,
    ) -> ScalarMutation {
        if self.routing_tree_rejects_control_mutation() {
            return ScalarMutation::Rejected;
        }
        if instrument_slot >= INSTRUMENT_SLOT_COUNT {
            return ScalarMutation::Rejected;
        }
        let slot = instrument_slot;
        if !self.sample_voice_pool.has_home() {
            return ScalarMutation::Rejected;
        }
        {
            let Some(bank) = self.sample_banks.get_mut(slot) else {
                return ScalarMutation::Rejected;
            };
            match id {
                SampleBankParamId::TuneSemis => {
                    set_clamped_f32(&mut bank.tune_semis, value, -24.0, 24.0, 1.0)
                }
                SampleBankParamId::AmpGainPct => {
                    set_clamped_f32(&mut bank.gain_pct, value, 0.0, SAMPLE_GAIN_MAX_PCT, 1.0)
                }
                SampleBankParamId::AmpVelocitySensitivityPct => {
                    set_clamped_f32(&mut bank.velocity_sensitivity_pct, value, 0.0, 100.0, 1.0)
                }
                SampleBankParamId::FilterCutoffHz => {
                    self.glide_instrument_param(slot, Glide::SampleCutoff, value)
                }
                SampleBankParamId::FilterResonance => {
                    self.glide_instrument_param(slot, Glide::SampleResonance, value)
                }
                SampleBankParamId::FilterEnvAmountPct => set_clamped_f32(
                    &mut bank.shape.filter_env_amount_pct,
                    value,
                    -100.0,
                    100.0,
                    1.0,
                ),
                SampleBankParamId::FilterKeyTrackingPct => set_clamped_f32(
                    &mut bank.shape.filter_key_tracking_pct,
                    value,
                    0.0,
                    100.0,
                    1.0,
                ),
                SampleBankParamId::AmpEnvAttackMs => {
                    set_clamped_f32(&mut bank.shape.amp_env.attack_ms, value, 0.0, 5000.0, 1.0)
                }
                SampleBankParamId::AmpEnvDecayMs => {
                    set_clamped_f32(&mut bank.shape.amp_env.decay_ms, value, 0.0, 5000.0, 1.0)
                }
                SampleBankParamId::AmpEnvSustainPct => {
                    set_clamped_f32(&mut bank.shape.amp_env.sustain_pct, value, 0.0, 100.0, 1.0)
                }
                SampleBankParamId::AmpEnvReleaseMs => {
                    set_clamped_f32(&mut bank.shape.amp_env.release_ms, value, 0.0, 10000.0, 1.0)
                }
                SampleBankParamId::FilterEnvAttackMs => set_clamped_f32(
                    &mut bank.shape.filter_env.attack_ms,
                    value,
                    0.0,
                    5000.0,
                    1.0,
                ),
                SampleBankParamId::FilterEnvDecayMs => {
                    set_clamped_f32(&mut bank.shape.filter_env.decay_ms, value, 0.0, 5000.0, 1.0)
                }
                SampleBankParamId::FilterEnvSustainPct => set_clamped_f32(
                    &mut bank.shape.filter_env.sustain_pct,
                    value,
                    0.0,
                    100.0,
                    1.0,
                ),
                SampleBankParamId::FilterEnvReleaseMs => set_clamped_f32(
                    &mut bank.shape.filter_env.release_ms,
                    value,
                    0.0,
                    10000.0,
                    1.0,
                ),
                id => {
                    let Some((sample_slot, field)) = id.sample_slot() else {
                        return ScalarMutation::Rejected;
                    };
                    let Some(playback) = bank.slots.get_mut(sample_slot).map(|s| &mut s.playback)
                    else {
                        return ScalarMutation::Rejected;
                    };
                    match field {
                        SampleSlotField::StartPct => {
                            set_clamped_f32(&mut playback.start_pct, value, 0.0, 100.0, 1.0)
                        }
                        SampleSlotField::LoopStartPct => {
                            set_clamped_f32(&mut playback.loop_start_pct, value, 0.0, 100.0, 1.0)
                        }
                        SampleSlotField::LoopEndPct => {
                            set_clamped_f32(&mut playback.loop_end_pct, value, 0.0, 100.0, 1.0)
                        }
                        SampleSlotField::LoopFadeMs => set_clamped_f32(
                            &mut playback.loop_fade_ms,
                            value,
                            0.0,
                            SAMPLE_LOOP_FADE_MAX_MS,
                            1.0,
                        ),
                        SampleSlotField::LoopMode => {
                            let mode = match value {
                                0.0 => SampleLoopMode::Off,
                                1.0 => SampleLoopMode::Forward,
                                2.0 => SampleLoopMode::PingPong,
                                _ => return ScalarMutation::Rejected,
                            };
                            if std::mem::replace(&mut playback.loop_mode, mode) == mode {
                                ScalarMutation::Unchanged
                            } else {
                                ScalarMutation::Changed
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn set_fx_bus_param(
        &mut self,
        bus_index: usize,
        slot_index: usize,
        id: FxParamId,
        value: f32,
    ) -> FxParamMutation {
        #[cfg(feature = "routing-tree-executor")]
        if self.routing_tree_assignment.is_some()
            && (self.routing_tree_source_event_sample_clock.is_none()
                || self.bus_mix.chains.is_empty())
        {
            self.reject_routing_tree_mutation();
            return FxParamMutation::Rejected;
        }
        let Some(chain) = self.bus_mix.chains.get_mut(bus_index) else {
            return FxParamMutation::Rejected;
        };
        let glide_frames = fx_param_glide_frames(self.sample_rate);
        chain.set_slot_param(slot_index, id, value, glide_frames)
    }

    pub fn set_global_fx_param(
        &mut self,
        slot_index: usize,
        id: FxParamId,
        value: f32,
    ) -> FxParamMutation {
        if self.routing_tree_rejects_control_mutation() {
            return FxParamMutation::Rejected;
        }
        let Some(params) = self.master_slot_params.get_mut(slot_index) else {
            return FxParamMutation::Rejected;
        };
        let glide_frames = fx_param_glide_frames(self.sample_rate);
        self.master_param_glides
            .set(slot_index, params, id, value, glide_frames)
    }
}

fn set_clamped_f32(
    current: &mut f32,
    value: f32,
    minimum: f32,
    maximum: f32,
    divisor: f32,
) -> ScalarMutation {
    if !value.is_finite() {
        return ScalarMutation::Rejected;
    }
    let next = (value / divisor).clamp(minimum / divisor, maximum / divisor);
    if current.to_bits() == next.to_bits() {
        ScalarMutation::Unchanged
    } else {
        *current = next;
        ScalarMutation::Changed
    }
}

fn combine_mutation(current: ScalarMutation, next: ScalarMutation) -> ScalarMutation {
    match (current, next) {
        (ScalarMutation::Changed, _) | (_, ScalarMutation::Changed) => ScalarMutation::Changed,
        (ScalarMutation::Rejected, _) | (_, ScalarMutation::Rejected) => ScalarMutation::Rejected,
        _ => ScalarMutation::Unchanged,
    }
}
