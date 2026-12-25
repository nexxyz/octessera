use super::algorithms::*;
use super::blend::crossfade;
use super::{FxBusParams, FxBusState, SyncedRates, PI};

pub(in crate::synth) fn process_fx_bus_slot(
    params: &FxBusParams,
    state: &mut FxBusState,
    synced: &SyncedRates,
    input: f32,
    source_signal: f32,
    sample_rate: u32,
) -> f32 {
    match *params {
        FxBusParams::None => input,
        FxBusParams::Tremolo { depth, .. } => {
            let FxBusState::Tremolo { phase } = state else {
                *state = FxBusState::Tremolo { phase: 0.0 };
                return input;
            };
            let gain = (1.0 - depth) + depth * ((crate::sine::sin_radians(*phase) + 1.0) * 0.5);
            *phase = wrap_phase(*phase + 2.0 * PI * synced.rate_hz / sample_rate as f32);
            input * gain
        }
        FxBusParams::Delay { feedback, mix, .. } => {
            process_delay(state, input, synced.time_ms, feedback, mix, sample_rate)
        }
        FxBusParams::ModDelay {
            depth_ms,
            base_ms,
            feedback,
            mix,
            ..
        } => process_mod_delay(
            state,
            input,
            ModDelayParams {
                rate_hz: synced.rate_hz,
                depth_ms,
                base_ms,
                feedback,
                mix,
            },
            sample_rate,
        ),
        FxBusParams::FilterLfo {
            kind,
            depth,
            center_hz,
            q,
            ..
        } => process_filter_lfo(
            state,
            input,
            FilterLfoParams {
                kind,
                rate_hz: synced.rate_hz,
                depth,
                center_hz,
                q,
            },
            sample_rate,
        ),
        FxBusParams::Reverb { mix, decay, damp } => {
            let FxBusState::Reverb {
                bufs,
                idxs,
                lp,
                input_gain,
            } = state
            else {
                return input;
            };
            let comb_input = input * input_gain.for_decay(decay);
            let wet = comb_bank_step(bufs, idxs, lp, [comb_input; 4], decay, damp)
                .iter()
                .fold(0.0, |wet, delayed| wet + delayed);
            crossfade(input, wet * 0.25, mix).clamp(-1.5, 1.5)
        }
        FxBusParams::Glitch { chance, mix, .. } => {
            process_glitch(state, input, chance, synced.time_ms, mix, sample_rate)
        }
        FxBusParams::AutoPan { depth, .. } => {
            let FxBusState::AutoPan { phase, pos } = state else {
                *state = FxBusState::AutoPan {
                    phase: 0.0,
                    pos: 0.5,
                };
                return input;
            };
            *pos = 0.5 + (crate::sine::sin_radians(*phase) * 0.5 * depth);
            *phase = wrap_phase(*phase + 2.0 * PI * synced.rate_hz / sample_rate as f32);
            input
        }
        FxBusParams::Duck {
            threshold,
            amount,
            attack_ms,
            ..
        } => process_duck_source(
            state,
            input,
            DuckParams {
                threshold,
                amount,
                attack_ms,
                release_ms: synced.time_ms,
            },
            source_signal,
            sample_rate,
        ),
        FxBusParams::Gate {
            threshold,
            amount,
            attack_ms,
            ..
        } => {
            let FxBusState::Gate(gate) = state else {
                debug_assert!(false, "a gate slot without its gate");
                return input;
            };
            process_gate(
                gate,
                input,
                &GateParams {
                    threshold,
                    amount,
                    attack_ms,
                    release_ms: synced.time_ms,
                },
                source_signal,
                sample_rate,
            )
        }
        FxBusParams::FilterFollow {
            center_hz,
            amount,
            q,
            attack_ms,
            ..
        } => {
            let FxBusState::FilterFollow(filter) = state else {
                debug_assert!(false, "a filter follow slot without its filter");
                return input;
            };
            process_filter_follow(
                filter,
                input,
                &FilterFollowParams {
                    center_hz,
                    amount,
                    q,
                    attack_ms,
                    release_ms: synced.time_ms,
                },
                source_signal,
                sample_rate,
            )
        }
        FxBusParams::Vocoder {
            mix,
            shift_semis,
            noise,
            attack_ms,
            release_ms,
            ..
        } => {
            let FxBusState::Vocoder(vocoder) = state else {
                debug_assert!(false, "a vocoder slot without its bands");
                return input;
            };
            process_vocoder(
                vocoder,
                input,
                &VocoderParams {
                    mix,
                    shift_semis,
                    noise,
                    attack_ms,
                    release_ms,
                },
                source_signal,
                sample_rate,
            )
        }
        FxBusParams::Saturator { drive, mix } => {
            let FxBusState::Saturator(curve) = state else {
                debug_assert!(false, "a saturator slot without its curve");
                return input;
            };
            process_saturator(curve, input, drive, mix)
        }
        FxBusParams::Distortion { drive, clip, mix } => process_distortion(input, drive, clip, mix),
        FxBusParams::Bitcrusher {
            rate_div,
            bits,
            mix,
        } => process_bitcrusher(state, input, rate_div, bits, mix),
        FxBusParams::Compressor {
            threshold_db,
            ratio,
            attack_ms,
            release_ms,
            makeup_db,
            mix,
        } => process_compressor(
            state,
            input,
            CompressorParams {
                threshold_db,
                ratio,
                attack_ms,
                release_ms,
                makeup_db,
                mix,
            },
            sample_rate,
        ),
        FxBusParams::Eq {
            low_gain_db,
            mid_gain_db,
            mid_freq_hz,
            mid_q,
            high_gain_db,
            mix,
        } => process_eq(
            state,
            input,
            EqParams {
                low_gain_db,
                mid_gain_db,
                mid_freq_hz,
                mid_q,
                high_gain_db,
                mix,
            },
            sample_rate,
        ),
        FxBusParams::Vinyl {
            saturation,
            crackle,
            warp_depth,
            mix,
        } => {
            let FxBusState::Vinyl(vinyl) = state else {
                *state = FxBusState::Vinyl(VinylState::new());
                return input;
            };
            process_vinyl_mono_bus(
                vinyl,
                input,
                VinylParams {
                    saturation,
                    crackle,
                    warp_depth,
                    mix,
                },
                sample_rate,
            )
        }
    }
}

#[cfg(test)]
mod level_tests;
#[cfg(test)]
mod time_tests;
