//! Every bus, master and Play FX type renders a fixed input to the same bits, so a change to how
//! an effect blends dry and wet cannot move its output by a single sample. The input holds
//! noise, silence, -0.0 and full scale; mixes run at 0, 0.37 and 1 and through a live change.

use super::control::MOMENTARY_FX_CAPACITY;
use super::render_momentary_fx::process_momentary_fx_states;
use super::{parse_momentary_fx_kind, MomentaryFxState};
use crate::synth::fx::{
    fx_bus_state_from_params, master_fx_state_from_params, process_fx_bus_slot,
    process_master_fx_slot,
};
use crate::synth::fx_params::compile_fx_bus_params;
use crate::synth::types::FxBusSlotConfig;
use crate::synth::MomentaryFxTarget;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const RATE: u32 = 48_000;
const FRAMES: usize = 6_000;
const PLAY_HOLD: usize = 24_000;
const MIXES: [f32; 3] = [0.0, 37.0, 100.0];
const GLIDE_START: usize = 3_000;
const GLIDE_FRAMES: usize = 480;

const BUS_TYPES: [&str; 17] = [
    "tremolo",
    "delay",
    "vibrato",
    "chorus",
    "flanger",
    "filter_lfo",
    "wah",
    "reverb",
    "glitch",
    "auto_pan",
    "duck",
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

const PLAY_TYPES: [&str; 11] = [
    "stutter",
    "freeze",
    "filter_sweep",
    "pitch_shift",
    "tape_stop",
    "reverse",
    "trance_gate",
    "dub_throw",
    "wash",
    "hp_riser",
    "crush",
];

fn fnv(hash: u64, value: f32) -> u64 {
    (hash ^ u64::from(value.to_bits())).wrapping_mul(0x0000_0100_0000_01b3)
}

/// Noise, then silence, -0.0, full scale and noise again; no platform maths.
fn input(frame: usize, seed: u32) -> f32 {
    match frame % 3_000 {
        1_000..=1_199 => 0.0,
        1_200..=1_399 => -0.0,
        1_400..=1_599 if frame.is_multiple_of(2) => 1.0,
        1_400..=1_599 => -1.0,
        _ => {
            let state = (frame as u32 ^ seed)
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
        "stutter" => &[("rateHz", 16.0)],
        "reverse" => &[("lengthMs", 100.0)],
        _ => &[],
    }
}

fn params(kind: &str, mix_pct: f32) -> BTreeMap<String, Value> {
    audible(kind)
        .iter()
        .map(|(key, value)| ((*key).to_string(), json!(value)))
        .chain([("mixPct".to_string(), json!(mix_pct))])
        .collect()
}

fn slot(kind: &str, mix_pct: f32) -> FxBusSlotConfig {
    FxBusSlotConfig::Config {
        kind: kind.to_string(),
        params: params(kind, mix_pct),
    }
}

/// Folds one output frame into the hash and counts it when it differs from the input.
fn fold(hash: &mut u64, changed: &mut usize, input: f32, outputs: &[f32]) {
    for out in outputs {
        *hash = fnv(*hash, *out);
        *changed += usize::from(out.to_bits() != input.to_bits());
    }
}

fn mix_runs() -> impl Iterator<Item = Option<f32>> {
    MIXES.into_iter().map(Some).chain([None])
}

fn bus_hash(kind: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325;
    let mut changed = 0;
    for mix in mix_runs() {
        let mut params = compile_fx_bus_params(&slot(kind, mix_at(mix, 0)));
        let mut state = fx_bus_state_from_params(&params, RATE);
        for frame in 0..FRAMES {
            if mix.is_none() {
                params = compile_fx_bus_params(&slot(kind, mix_at(mix, frame)));
            }
            let x = input(frame, 7);
            let out = process_fx_bus_slot(&params, &mut state, x, input(frame, 99), RATE);
            fold(&mut hash, &mut changed, x, &[out]);
        }
    }
    // Auto Pan only moves the pan position the bus applies later.
    assert!(
        kind == "auto_pan" || changed > FRAMES,
        "{kind} barely changes its input"
    );
    hash
}

fn master_hash(kind: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325;
    let mut changed = 0;
    for mix in mix_runs() {
        let mut params = compile_fx_bus_params(&slot(kind, mix_at(mix, 0)));
        let mut state = master_fx_state_from_params(&params);
        for frame in 0..FRAMES {
            if mix.is_none() {
                params = compile_fx_bus_params(&slot(kind, mix_at(mix, frame)));
            }
            let x = input(frame, 11);
            let (left, right) = process_master_fx_slot(&params, &mut state, x, x, RATE);
            fold(&mut hash, &mut changed, x, &[left, right]);
        }
    }
    assert!(changed > FRAMES, "{kind} barely changes its input");
    hash
}

/// Presses the effect, holds it, releases it and runs until it ends; the last run retires the
/// releasing tail through its fade, as a new press over it does.
fn play_hash(fx_type: &str) -> u64 {
    let kind = parse_momentary_fx_kind(fx_type).expect("known Play FX type");
    let mut hash = 0xcbf2_9ce4_8422_2325;
    let mut changed = 0;
    for (run, mix) in MIXES.into_iter().enumerate() {
        let params = params(fx_type, mix);
        let target = MomentaryFxTarget::Global;
        let mut states = vec![MomentaryFxState::new(
            fx_type.to_string(),
            kind,
            &params,
            target,
            RATE,
        )];
        let mut retired: [Option<MomentaryFxState>; MOMENTARY_FX_CAPACITY] =
            std::array::from_fn(|_| None);
        let mut frame = 0;
        while !states.is_empty() && frame < 60 * RATE as usize {
            if frame == PLAY_HOLD && states[0].stop() {
                break;
            }
            if run == 2 && frame == PLAY_HOLD + 200 {
                states[0].begin_retire_fade(RATE);
            }
            let x = input(frame, 31);
            let (left, right) = process_momentary_fx_states(
                &mut states,
                target,
                x,
                input(frame, 57),
                Some(&mut retired),
            );
            fold(&mut hash, &mut changed, x, &[left]);
            hash = fnv(hash, right);
            frame += 1;
        }
        hash = fnv(hash, frame as f32);
    }
    assert!(changed > FRAMES, "{fx_type} barely changes its input");
    hash
}

fn hashes(types: &[&'static str], hash: fn(&str) -> u64) -> Vec<(&'static str, u64)> {
    types.iter().map(|kind| (*kind, hash(kind))).collect()
}

/// Pinned from the per-effect blends at main 1cb7c7a3e.
#[test]
fn bus_fx_keep_their_bits() {
    assert_eq!(
        hashes(&BUS_TYPES, bus_hash),
        vec![
            ("tremolo", 0x089d_ea2e_1a2e_6795),
            ("delay", 0xd03c_1c1c_974d_4bcc),
            ("vibrato", 0xfb2f_ffcf_27c8_5b87),
            ("chorus", 0xb4b0_8edc_060e_507e),
            ("flanger", 0xfc94_400d_5b7f_adcf),
            ("filter_lfo", 0x6a72_f912_a8d5_02f5),
            ("wah", 0xe76a_c0d4_4a76_ba2d),
            ("reverb", 0xb7a9_a2a0_e509_9808),
            ("glitch", 0xf7e9_2ef2_a949_cd8b),
            ("auto_pan", 0x9fe8_522b_fea9_4185),
            ("duck", 0x3dc2_c513_2e89_6215),
            ("saturator", 0xe9e8_53e5_1101_77ba),
            ("distortion", 0x35e7_b6cd_a0bd_3303),
            ("bitcrusher", 0x217a_27c6_ca68_ba61),
            ("compressor", 0x1f5e_7f72_c1bb_a59c),
            ("eq", 0x225d_0b0e_ffcb_6229),
            ("vinyl", 0x802d_d73c_f405_5fb9),
        ]
    );
}

#[test]
fn master_fx_keep_their_bits() {
    assert_eq!(
        hashes(&MASTER_TYPES, master_hash),
        vec![
            ("saturator", 0x2bbf_73c4_e35d_4699),
            ("distortion", 0x51c2_3b91_a3c3_4d15),
            ("bitcrusher", 0x38e7_0585_a00c_a56d),
            ("compressor", 0x076f_07ce_5d58_4783),
            ("eq", 0xc71f_f0ae_bd72_14ff),
            ("vinyl", 0x9e02_7fd6_adac_6715),
        ]
    );
}

#[test]
fn play_fx_keep_their_bits() {
    assert_eq!(
        hashes(&PLAY_TYPES, play_hash),
        vec![
            ("stutter", 0x4434_3f7a_012c_8b13),
            ("freeze", 0x1776_24af_247e_1979),
            ("filter_sweep", 0x494a_01f8_beb5_71af),
            ("pitch_shift", 0xedb2_ac0b_2245_3bf8),
            ("tape_stop", 0x0286_9963_05aa_5945),
            ("reverse", 0xd918_0f72_e728_c1a5),
            ("trance_gate", 0xbcf1_197e_dfa5_3a80),
            ("dub_throw", 0x0c10_c058_602b_d290),
            ("wash", 0xa310_e8db_e05b_9651),
            ("hp_riser", 0x8718_b090_dbbd_5c27),
            ("crush", 0x20c6_84eb_1296_e1f6),
        ]
    );
}
