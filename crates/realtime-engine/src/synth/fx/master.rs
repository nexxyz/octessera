use super::algorithms::*;
use super::blend::crossfade2;
use super::{master_fx_state_from_params, FxBusParams, MasterFxState};

pub(in crate::synth) fn process_master_fx_slot(
    params: &FxBusParams,
    state: &mut MasterFxState,
    left: f32,
    right: f32,
    sample_rate: u32,
) -> (f32, f32) {
    match *params {
        FxBusParams::None => (left, right),
        FxBusParams::Saturator { drive, mix } => {
            let MasterFxState::Saturator(curve) = state else {
                debug_assert!(false, "a saturator slot without its curve");
                return (left, right);
            };
            (
                process_saturator(curve, left, drive, mix),
                process_saturator(curve, right, drive, mix),
            )
        }
        FxBusParams::Distortion { drive, clip, mix } => (
            process_distortion(left, drive, clip, mix),
            process_distortion(right, drive, clip, mix),
        ),
        FxBusParams::Compressor {
            threshold_db,
            ratio,
            attack_ms,
            release_ms,
            makeup_db,
            mix,
        } => {
            let MasterFxState::Compressor { env } = state else {
                *state = MasterFxState::Compressor { env: 0.0 };
                return (left, right);
            };
            let params = CompressorParams {
                threshold_db,
                ratio,
                attack_ms,
                release_ms,
                makeup_db,
                mix,
            };
            let detector = left.abs().max(right.abs());
            let gain = compressor_gain(env, detector, &params, sample_rate);
            crossfade2((left, right), (left * gain, right * gain), mix)
        }
        FxBusParams::Eq {
            low_gain_db,
            mid_gain_db,
            mid_freq_hz,
            mid_q,
            high_gain_db,
            mix,
        } => {
            let MasterFxState::Eq { left: l, right: r } = state else {
                *state = master_fx_state_from_params(params);
                return (left, right);
            };
            let eq_params = EqParams {
                low_gain_db,
                mid_gain_db,
                mid_freq_hz,
                mid_q,
                high_gain_db,
                mix,
            };
            let wet_l = process_eq_channel(l.as_mut(), left, &eq_params, sample_rate);
            let wet_r = process_eq_channel(r.as_mut(), right, &eq_params, sample_rate);
            crossfade2((left, right), (wet_l, wet_r), mix)
        }
        FxBusParams::Vinyl {
            saturation,
            crackle,
            warp_depth,
            mix,
        } => {
            let MasterFxState::Vinyl(vinyl) = state else {
                *state = MasterFxState::Vinyl(VinylState::new());
                return (left, right);
            };
            process_vinyl_stereo(
                vinyl,
                left,
                right,
                VinylParams {
                    saturation,
                    crackle,
                    warp_depth,
                    mix,
                },
                sample_rate,
            )
        }
        FxBusParams::Bitcrusher {
            rate_div,
            bits,
            mix,
        } => {
            let MasterFxState::Bitcrusher {
                count: [count_l, count_r],
                last: [last_l, last_r],
            } = state
            else {
                *state = master_fx_state_from_params(params);
                return (left, right);
            };
            (
                crush_sample(count_l, last_l, left, rate_div, bits, mix),
                crush_sample(count_r, last_r, right, rate_div, bits, mix),
            )
        }
        FxBusParams::Tremolo { .. }
        | FxBusParams::Delay { .. }
        | FxBusParams::ModDelay { .. }
        | FxBusParams::FilterLfo { .. }
        | FxBusParams::Reverb { .. }
        | FxBusParams::Glitch { .. }
        | FxBusParams::AutoPan { .. }
        | FxBusParams::Duck { .. }
        | FxBusParams::Gate { .. }
        | FxBusParams::FilterFollow { .. }
        | FxBusParams::Vocoder { .. } => (left, right),
    }
}
