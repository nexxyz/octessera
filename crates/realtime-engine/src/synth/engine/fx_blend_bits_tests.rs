//! Every blend style matches its formula bit for bit, and every bus and master FX type with a
//! mix crossfades its dry input with its own wet render, so a change to how an effect blends
//! cannot move its output by a single sample. Both sides run in one process, so the platform's
//! maths cancels out. The input holds noise, silence, -0.0 and full scale; mixes run at 0, 0.37
//! and 1 and through a live change.

use crate::synth::fx::blend::{crossfade, crossfade2, crossfade_or_dry2, lerp2, send2};
use crate::synth::fx::{
    fx_bus_state_from_params, master_fx_state_from_params, process_fx_bus_slot,
    process_master_fx_slot,
};
use crate::synth::fx_params::{compile_fx_bus_params, FxBusParams};
use crate::synth::types::FxBusSlotConfig;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const RATE: u32 = 48_000;
const FRAMES: usize = 6_000;
const MIXES: [f32; 3] = [0.0, 37.0, 100.0];
const GLIDE_START: usize = 3_000;
const GLIDE_FRAMES: usize = 480;

const BUS_TYPES: [&str; 12] = [
    "delay",
    "vibrato",
    "chorus",
    "flanger",
    "reverb",
    "glitch",
    "saturator",
    "distortion",
    "bitcrusher",
    "compressor",
    "eq",
    "vinyl",
];

const MASTER_TYPES: [&str; 6] = [
    "saturator",
    "distortion",
    "bitcrusher",
    "compressor",
    "eq",
    "vinyl",
];

/// The applied mix and the left and right output of one frame.
type Frame = (f32, [f32; 2]);

/// Noise, then silence, -0.0, full scale and noise again.
fn input(frame: usize) -> f32 {
    match frame % 3_000 {
        1_000..=1_199 => 0.0,
        1_200..=1_399 => -0.0,
        1_400..=1_599 if frame.is_multiple_of(2) => 1.0,
        1_400..=1_599 => -1.0,
        _ => {
            let state = (frame as u32 ^ 7)
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223);
            ((state >> 8) as f32 / (1 << 23) as f32 - 1.0) * 0.8
        }
    }
}

/// The mix at `frame`: fixed, or for the live run a 10 ms ramp from 20 % to 90 %.
fn mix_at(mix: Option<f32>, frame: usize) -> f32 {
    mix.unwrap_or_else(|| {
        let pos = frame.saturating_sub(GLIDE_START).min(GLIDE_FRAMES) as f32;
        20.0 + 70.0 * pos / GLIDE_FRAMES as f32
    })
}

/// Settings that make each effect change the signal: a flat EQ or a rare glitch would not.
fn audible(kind: &str) -> &'static [(&'static str, f32)] {
    match kind {
        "eq" => &[("lowGainDb", 6.0), ("midGainDb", -4.0), ("highGainDb", 5.0)],
        "glitch" => &[("chancePct", 60.0), ("sliceMs", 20.0)],
        _ => &[],
    }
}

fn compiled(kind: &str, mix: Option<f32>, frame: usize) -> FxBusParams {
    let params: BTreeMap<String, Value> = audible(kind)
        .iter()
        .map(|(key, value)| ((*key).to_string(), json!(value)))
        .chain([("mixPct".to_string(), json!(mix_at(mix, frame)))])
        .collect();
    compile_fx_bus_params(&FxBusSlotConfig::Config {
        kind: kind.to_string(),
        params,
    })
}

fn mix_of(params: &FxBusParams) -> f32 {
    match *params {
        FxBusParams::Delay { mix, .. }
        | FxBusParams::ModDelay { mix, .. }
        | FxBusParams::Reverb { mix, .. }
        | FxBusParams::Glitch { mix, .. }
        | FxBusParams::Saturator { mix, .. }
        | FxBusParams::Distortion { mix, .. }
        | FxBusParams::Bitcrusher { mix, .. }
        | FxBusParams::Compressor { mix, .. }
        | FxBusParams::Eq { mix, .. }
        | FxBusParams::Vinyl { mix, .. } => mix,
        _ => panic!("{params:?} has no mix"),
    }
}

fn bus_render(kind: &str, mix: Option<f32>) -> Vec<Frame> {
    let mut params = compiled(kind, mix, 0);
    let mut state = fx_bus_state_from_params(&params, RATE);
    (0..FRAMES)
        .map(|frame| {
            if mix.is_none() {
                params = compiled(kind, mix, frame);
            }
            let out = process_fx_bus_slot(
                &params,
                &mut state,
                &crate::synth::fx::SyncedRates::resolved(&params, 120.0),
                input(frame),
                0.0,
                RATE,
            );
            (mix_of(&params), [out, out])
        })
        .collect()
}

fn master_render(kind: &str, mix: Option<f32>) -> Vec<Frame> {
    let mut params = compiled(kind, mix, 0);
    let mut state = master_fx_state_from_params(&params);
    (0..FRAMES)
        .map(|frame| {
            if mix.is_none() {
                params = compiled(kind, mix, frame);
            }
            let x = input(frame);
            let (left, right) = process_master_fx_slot(&params, &mut state, x, x, RATE);
            (mix_of(&params), [left, right])
        })
        .collect()
}

/// The wet signal is the render at mix 1; its state never reads the mix, so every other mix
/// must be `dry * (1 - mix) + wet * mix` of the same frames. The delays and the reverb clamp to
/// ±1.5; no wet sample may sit there, or the mix-1 render would not be the wet signal.
fn assert_crossfades(kind: &str, render: fn(&str, Option<f32>) -> Vec<Frame>) {
    let wet = render(kind, Some(100.0));
    let mut changed = 0;
    for (frame, (mix, wet)) in wet.iter().enumerate() {
        assert_eq!(*mix, 1.0, "{kind} full mix");
        for wet in wet {
            assert_ne!(wet.abs(), 1.5, "{kind} wet at frame {frame} may be clamped");
            changed += usize::from(wet.to_bits() != input(frame).to_bits());
        }
    }
    assert!(changed > FRAMES / 4, "{kind} barely changes its input");
    for run in MIXES.into_iter().map(Some).chain([None]) {
        for (frame, ((mix, out), (_, wet))) in render(kind, run).iter().zip(&wet).enumerate() {
            let dry = input(frame);
            for (out, wet) in out.iter().zip(wet) {
                let expected = dry * (1.0 - mix) + wet * mix;
                assert_eq!(
                    out.to_bits(),
                    expected.to_bits(),
                    "{kind} at mix {mix}, frame {frame}: {out} is not {expected}"
                );
            }
        }
    }
}

#[test]
fn bus_fx_crossfade_their_own_wet_signal() {
    for kind in BUS_TYPES {
        assert_crossfades(kind, bus_render);
    }
}

#[test]
fn master_fx_crossfade_their_own_wet_signal() {
    for kind in MASTER_TYPES {
        assert_crossfades(kind, master_render);
    }
}

/// Play FX shape their amount with envelopes inside the voice, so their styles are checked here
/// on the input's noise, zeros, -0.0 and full scale.
#[test]
fn blend_styles_follow_their_formulas() {
    let bits = |(l, r): (f32, f32)| (l.to_bits(), r.to_bits());
    for frame in (0..FRAMES).step_by(7) {
        let (dry, wet) = (
            (input(frame), input(frame + 1)),
            (input(frame + 2), -input(frame)),
        );
        for amount in [0.0, 0.2, 0.37, 0.61, 0.9, 1.0] {
            let crossfaded = (
                dry.0 * (1.0 - amount) + wet.0 * amount,
                dry.1 * (1.0 - amount) + wet.1 * amount,
            );
            let lerped = (
                dry.0 + (wet.0 - dry.0) * amount,
                dry.1 + (wet.1 - dry.1) * amount,
            );
            let sent = (dry.0 + wet.0 * amount, dry.1 + wet.1 * amount);
            let or_dry = if amount == 0.0 { dry } else { crossfaded };
            let at = format!("dry {dry:?}, wet {wet:?}, amount {amount}");
            assert_eq!(
                crossfade(dry.0, wet.0, amount).to_bits(),
                crossfaded.0.to_bits(),
                "crossfade {at}"
            );
            assert_eq!(
                bits(crossfade2(dry, wet, amount)),
                bits(crossfaded),
                "crossfade2 {at}"
            );
            assert_eq!(
                bits(crossfade_or_dry2(dry, wet, amount)),
                bits(or_dry),
                "or_dry {at}"
            );
            assert_eq!(bits(lerp2(dry, wet, amount)), bits(lerped), "lerp2 {at}");
            assert_eq!(bits(send2(dry, wet, amount)), bits(sent), "send2 {at}");
        }
    }
}

/// One Play FX voice of `kind` held on the master for `frames` frames of the input, at `mix`
/// on its `key`.
fn play_fx_render(kind: &str, key: &str, mix: f32, frames: usize) -> Vec<(f32, f32)> {
    use super::momentary_fx_state::MomentaryFxState;
    use super::render_momentary_fx::process_momentary_fx_states;
    use crate::synth::MomentaryFxTarget;
    let params = BTreeMap::from([(key.to_string(), json!(mix))]);
    let fx_kind = super::parse_momentary_fx_kind(kind).expect("known type");
    let target = MomentaryFxTarget::Global;
    let mut states = vec![MomentaryFxState::new(
        kind.into(),
        fx_kind,
        &params,
        target,
        RATE,
    )];
    (0..frames)
        .map(|frame| {
            let (left, right) = (input(frame), input(frame + 1));
            process_momentary_fx_states(&mut states, target, left, right, None)
        })
        .collect()
}

/// The crossfading Play FX, held past their attack ramps and before any release, play at mix
/// 0.37 exactly `crossfade(dry, out, 0.37)` of what they play at mix 1 from the same input.
#[test]
fn crossfading_play_fx_crossfade_their_own_wet_signal_while_held() {
    let frames = 2 * RATE as usize;
    let hold = RATE as usize..frames;
    for (kind, key) in [
        ("stutter", "depthPct"),
        ("pitch_shift", "mixPct"),
        ("freeze", "mixPct"),
        ("crush", "mixPct"),
    ] {
        let wet = play_fx_render(kind, key, 100.0, frames);
        let mixed = play_fx_render(kind, key, 37.0, frames);
        let mut changed = 0;
        for frame in hold.clone() {
            let dry = (input(frame), input(frame + 1));
            changed += usize::from(wet[frame].0.to_bits() != dry.0.to_bits());
            let expected = crossfade2(dry, wet[frame], 0.37);
            assert_eq!(
                (mixed[frame].0.to_bits(), mixed[frame].1.to_bits()),
                (expected.0.to_bits(), expected.1.to_bits()),
                "{kind} at frame {frame}: {:?} is not {expected:?}",
                mixed[frame]
            );
        }
        assert!(changed > hold.len() / 4, "{kind} barely changes its input");
    }
}
