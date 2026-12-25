//! Every bus and Global FX number parameter at its minimum, default and maximum, the others at
//! their defaults, on one fixed input at 44.1 kHz: each setting must sound, peak at or below full
//! scale, and sound different from the other two.
use crate::synth::fx::{
    fx_bus_state_from_params, master_fx_state_from_params, process_fx_bus_slot,
    process_master_fx_slot, FxBusState, SyncedRates,
};
use crate::synth::fx_params::compile_fx_bus_params;
use crate::synth::tempo_clock::Beat;
use crate::synth::{fx_param_saved_range, FxBusSlotConfig, FxParamId};
use serde_json::json;
use std::collections::BTreeMap;
use std::f32::consts::TAU;

const SAMPLE_RATE: u32 = 44_100;
/// Two seconds, or eight for Delay so its longest Time echoes inside the render.
const SECONDS: usize = 2;
const DELAY_SECONDS: usize = 8;
const BUS_TYPES: [&str; 20] = [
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
    "gate",
    "filter_follow",
    "vocoder",
    "saturator",
    "distortion",
    "bitcrusher",
    "compressor",
    "eq",
    "vinyl",
];
const GLOBAL_TYPES: [&str; 6] = [
    "vinyl",
    "eq",
    "compressor",
    "saturator",
    "distortion",
    "bitcrusher",
];
const COMPILED_KEYS: [&str; 2] = ["depthMs", "baseMs"];
/// Settings the swept ones need to be heard: a flat EQ ignores its Mid Freq, Mid Q and Mix, and
/// at 8% Chance a Glitch of 1/16 or longer never repeats in the render.
const CONTEXT: [(&str, &str, f32); 2] = [("eq", "midGainDb", 9.0), ("glitch", "chancePct", 50.0)];
/// A note's pulses, Phase Lock and Phase sound only with their Mode on Note, so they sweep there.
const NOTE_MODE: [(&str, &str); 6] = [
    ("timePulses", "timeMode"),
    ("ratePulses", "rateMode"),
    ("phaseLock", "rateMode"),
    ("phaseDeg", "rateMode"),
    ("slicePulses", "sliceMode"),
    ("releasePulses", "releaseMode"),
];
/// The tempo clock's pulse rate at the sweep's 120 BPM.
const PULSES_PER_SECOND: f64 = 48.0;
/// The sweep resolves the clock-timed values once per this many frames, as a block does.
const BLOCK_FRAMES: usize = 64;
/// Findings accepted on purpose: the check each option is let off, with the reason.
const EXCUSED: [(&str, &str, &str, &str); 7] = [
    (
        "delay",
        "spreadPct",
        "sound the same",
        "Spread widens the bus output after the slot; spread_balance_tests cover it",
    ),
    (
        "delay",
        "timeMode",
        "sound the same",
        "deliberate: note mode lands on 1/8 at 120 BPM, the 250 ms default; delay_clock_tests cover it",
    ),
    (
        "tremolo",
        "rateMode",
        "sound the same",
        "deliberate: note mode runs 1/8 at 120 BPM, as fast as the 4 Hz default; only the speed matches, the locked phase differs, which this sweep's level checks do not tell apart; lfo_clock_tests cover it",
    ),
    (
        "filter_lfo",
        "rateMode",
        "sound the same",
        "deliberate: note mode runs 1/1 at 120 BPM, as fast as the 0.5 Hz default; only the speed matches, the locked phase differs, which this sweep's level checks do not tell apart; lfo_clock_tests cover it",
    ),
    (
        "compressor",
        "makeupDb",
        "peaks above full scale",
        "24 dB of makeup is for heavy squeezing; at the default -24 dB threshold it is too loud",
    ),
    (
        "gate",
        "threshold",
        "silent",
        "the source peaks at 0.8, so a gate waiting for full scale never opens",
    ),
    (
        "filter_follow",
        "q",
        "peaks above full scale",
        "between hits the filter rests on one partial, which Q 20 makes ring; the output still stops at 1.5",
    ),
];

fn frames(kind: &str) -> usize {
    SAMPLE_RATE as usize
        * if kind == "delay" {
            DELAY_SECONDS
        } else {
            SECONDS
        }
}

/// Chord stabs, one every 250 ms, decaying to silence by the last half second.
fn input(frame: usize) -> f32 {
    let t = frame as f32 / SAMPLE_RATE as f32;
    if t >= 1.5 {
        return 0.0;
    }
    let envelope = (-(t % 0.25) * 12.0).exp();
    let chord = [110.0, 277.0, 660.0, 2_300.0]
        .iter()
        .map(|hz| (TAU * hz * t).sin())
        .sum::<f32>();
    chord * envelope * 0.12
}

/// A kick-like pulse twice a second for the FX that listen to a source.
fn listened_source(frame: usize) -> f32 {
    let t = frame as f32 / SAMPLE_RATE as f32;
    (-(t % 0.5) * 20.0).exp() * 0.8
}

fn keys(kind: &str) -> Vec<String> {
    FxParamId::ALL
        .iter()
        .map(|id| {
            serde_json::to_value(id)
                .unwrap()
                .as_str()
                .unwrap()
                .to_string()
        })
        .chain(COMPILED_KEYS.iter().map(|key| key.to_string()))
        .filter(|key| fx_param_saved_range(kind, key).is_some())
        .collect()
}

fn config(kind: &str, key: &str, value: f32) -> FxBusSlotConfig {
    let mut params: BTreeMap<String, serde_json::Value> = CONTEXT
        .iter()
        .filter(|(context_kind, _, _)| *context_kind == kind)
        .map(|(_, context_key, value)| (context_key.to_string(), json!(value)))
        .collect();
    if let Some((_, mode)) = NOTE_MODE.iter().find(|(note, _)| *note == key) {
        params.insert((*mode).into(), json!(1));
    }
    params.insert(key.into(), json!(value));
    FxBusSlotConfig::Config {
        kind: kind.into(),
        params,
    }
}

/// The mono bus output; Auto Pan reports its pan position instead, since it moves only that. The
/// clock-timed values follow a steady 120 BPM clock block by block.
fn render_bus(kind: &str, key: &str, value: f32) -> Vec<f32> {
    let params = compile_fx_bus_params(&config(kind, key, value));
    let mut state = fx_bus_state_from_params(&params, SAMPLE_RATE);
    let mut synced = SyncedRates::FRESH;
    (0..frames(kind))
        .map(|frame| {
            if frame % BLOCK_FRAMES == 0 {
                let tempo = Beat {
                    pulse: frame as f64 * PULSES_PER_SECOND / f64::from(SAMPLE_RATE),
                    ..Beat::DEFAULT
                };
                synced.follow(&params, &mut state, tempo.bpm, SAMPLE_RATE);
                synced.lock_phase(&params, &mut state, &tempo);
            }
            let x = input(frame);
            let y = process_fx_bus_slot(
                &params,
                &mut state,
                &synced,
                x,
                listened_source(frame),
                SAMPLE_RATE,
            );
            match state {
                FxBusState::AutoPan { pos, .. } => x * pos,
                _ => y,
            }
        })
        .collect()
}

fn render_global(kind: &str, key: &str, value: f32) -> Vec<f32> {
    let params = compile_fx_bus_params(&config(kind, key, value));
    let mut state = master_fx_state_from_params(&params);
    (0..frames(kind))
        .flat_map(|frame| {
            let x = input(frame);
            let (l, r) = process_master_fx_slot(&params, &mut state, x, -x * 0.5, SAMPLE_RATE);
            [l, r]
        })
        .collect()
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt()
}

/// What is wrong with one rendered setting, if anything.
fn fault(output: &[f32]) -> Option<String> {
    if output.iter().any(|sample| !sample.is_finite()) {
        return Some("non-finite".into());
    }
    let level = rms(output);
    if level < 1.0e-3 {
        return Some(format!("silent (rms {level:.5})"));
    }
    let peak = output
        .iter()
        .fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
    if peak > 1.0 {
        return Some(format!("peaks above full scale ({peak:.3})"));
    }
    None
}

/// The level of the difference between two renders against the first, in dB.
fn difference_db(a: &[f32], b: &[f32]) -> f32 {
    let diff: Vec<f32> = a.iter().zip(b).map(|(a, b)| a - b).collect();
    20.0 * (rms(&diff).max(1.0e-12) / rms(a).max(1.0e-12)).log10()
}

fn sweep(kind: &str, render: fn(&str, &str, f32) -> Vec<f32>, findings: &mut Vec<String>) {
    for key in keys(kind) {
        let (min, max, default) = fx_param_saved_range(kind, &key).unwrap();
        let mut values = if key == "phaseDeg" {
            // 0 and 360 are one point of the wave, so Phase sweeps its default against the top.
            vec![default, 90.0]
        } else {
            vec![min, default, max]
        };
        values.dedup();
        let renders: Vec<Vec<f32>> = values
            .iter()
            .map(|value| render(kind, &key, *value))
            .collect();
        let mut found = Vec::new();
        for (value, output) in values.iter().zip(&renders) {
            if let Some(fault) = fault(output) {
                found.push(format!("{kind}.{key} = {value}: {fault}"));
            }
        }
        for pair in [(0, 1), (1, 2), (0, 2)] {
            let (Some(a), Some(b)) = (renders.get(pair.0), renders.get(pair.1)) else {
                continue;
            };
            let db = difference_db(a, b);
            if db < -60.0 {
                found.push(format!(
                    "{kind}.{key}: {} and {} sound the same ({db:.1} dB)",
                    values[pair.0], values[pair.1]
                ));
            }
        }
        findings.extend(found.into_iter().filter(|finding| {
            !EXCUSED.iter().any(|(excused_kind, excused_key, check, _)| {
                *excused_kind == kind && *excused_key == key && finding.contains(check)
            })
        }));
    }
}

/// Root mean square of `output` between `from` and `to` seconds.
fn window_rms(output: &[f32], from: f32, to: f32) -> f32 {
    let at = |seconds: f32| (seconds * SAMPLE_RATE as f32) as usize;
    rms(&output[at(from)..at(to)])
}

#[test]
fn the_longest_delay_time_echoes_six_seconds_later() {
    let (_, longest_ms, _) = fx_param_saved_range("delay", "timeMs").unwrap();
    assert_eq!(longest_ms, 6_000.0);
    let output = render_bus("delay", "timeMs", longest_ms);
    assert!(
        window_rms(&output, 2.0, 5.95) < 1.0e-6,
        "nothing before the echo"
    );
    assert!(
        window_rms(&output, 6.0, 7.5) > 1.0e-2,
        "the echo lands at 6 s"
    );
}

#[test]
fn every_fx_option_sounds_stays_below_full_scale_and_changes_the_sound() {
    let mut findings = Vec::new();
    for kind in BUS_TYPES {
        sweep(kind, render_bus, &mut findings);
    }
    for kind in GLOBAL_TYPES {
        sweep(kind, render_global, &mut findings);
    }
    assert!(
        findings.is_empty(),
        "{}",
        findings.join(
            "
"
        )
    );
}
