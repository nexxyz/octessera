use super::*;
use crate::synth::fx_param::apply_fx_param;
use crate::synth::fx_params::compile_fx_bus_params;
use crate::synth::tests::FX_KIND_NAMES;
use crate::synth::FxBusSlotConfig;
use serde_json::{json, Value};

const LFO_TYPES: [&str; 7] = [
    "tremolo",
    "vibrato",
    "chorus",
    "flanger",
    "filter_lfo",
    "wah",
    "auto_pan",
];

fn params(kind: &str, values: &[(&str, Value)]) -> FxBusParams {
    compile_fx_bus_params(&FxBusSlotConfig::Config {
        kind: kind.into(),
        params: values
            .iter()
            .map(|(key, value)| (key.to_string(), value.clone()))
            .collect(),
    })
}

fn tremolo_phase(state: &FxBusState) -> f32 {
    match state {
        FxBusState::Tremolo { phase } => *phase,
        _ => panic!("tremolo state"),
    }
}

#[test]
fn a_fixed_rate_slice_or_release_passes_straight_through() {
    for kind in LFO_TYPES {
        let fixed = params(kind, &[("rateHz", json!(3.3)), ("ratePulses", json!(2))]);
        let synced = SyncedRates::resolved(&fixed, 177.0);
        assert_eq!(synced.rate_hz, 3.3, "{kind}");
    }
    let glitch = params(
        "glitch",
        &[("sliceMs", json!(77)), ("slicePulses", json!(2))],
    );
    assert_eq!(SyncedRates::resolved(&glitch, 90.0).time_ms, 77.0);
    let duck = params("duck", &[("releaseMs", json!(333))]);
    assert_eq!(SyncedRates::resolved(&duck, 90.0).time_ms, 333.0);
}

#[test]
fn a_note_rate_runs_at_its_tempo_and_clamps_to_the_rate_row() {
    let quarter = [("rateMode", json!(1)), ("ratePulses", json!(24))];
    for kind in LFO_TYPES {
        let synced = SyncedRates::resolved(&params(kind, &quarter), 120.0);
        assert_eq!(synced.rate_hz, 2.0, "{kind}: 1/4 at 120 BPM");
    }
    let fastest = [("rateMode", json!(1)), ("ratePulses", json!(2))];
    let tremolo = SyncedRates::resolved(&params("tremolo", &fastest), 240.0);
    assert_eq!(tremolo.rate_hz, 40.0, "1/32T at 240 BPM is 48 Hz");
    let chorus = SyncedRates::resolved(&params("chorus", &fastest), 120.0);
    assert_eq!(chorus.rate_hz, 20.0, "1/32T at 120 BPM is 24 Hz");
    let slowest = [("rateMode", json!(1)), ("ratePulses", json!(768))];
    let pan = SyncedRates::resolved(&params("auto_pan", &slowest), 20.0);
    assert_eq!(pan.rate_hz, 0.02, "8/1 at 20 BPM is 0.0104 Hz");
}

#[test]
fn a_note_slice_and_release_last_their_note_inside_their_rows() {
    let slice = |pulses: u32, bpm: f32| {
        let glitch = params(
            "glitch",
            &[("sliceMode", json!(1)), ("slicePulses", json!(pulses))],
        );
        SyncedRates::resolved(&glitch, bpm).time_ms
    };
    assert_eq!(slice(6, 120.0), 125.0, "1/16 at 120 BPM");
    assert_eq!(slice(24, 20.0), 500.0, "a 3 s quarter stops at 500 ms");
    for kind in ["duck", "gate", "filter_follow"] {
        let release = |pulses: u32, bpm: f32| {
            let params = params(
                kind,
                &[("releaseMode", json!(1)), ("releasePulses", json!(pulses))],
            );
            SyncedRates::resolved(&params, bpm).time_ms
        };
        assert_eq!(release(12, 120.0), 250.0, "{kind}: 1/8 at 120 BPM");
        assert_eq!(release(96, 90.0), 2_666.666_7, "{kind}: 1/1 at 90 BPM");
    }
}

#[test]
fn a_locked_note_lfo_takes_its_phase_from_the_clock() {
    let locked = params(
        "tremolo",
        &[("rateMode", json!(1)), ("ratePulses", json!(24))],
    );
    let mut state = FxBusState::Tremolo { phase: 1.0 };
    let mut synced = SyncedRates::resolved(&locked, 120.0);
    let on_the_beat = Beat {
        pulse: 48.0,
        ..Beat::DEFAULT
    };
    synced.lock_phase(&locked, &mut state, &on_the_beat);
    let bottom = tremolo_phase(&state) - 1.5 * PI;
    assert!(bottom.abs() < 1.0e-6, "the bottom of the sine on the beat");
    let an_eighth_later = Beat {
        pulse: 60.0,
        ..on_the_beat
    };
    synced.lock_phase(&locked, &mut state, &an_eighth_later);
    assert!((tremolo_phase(&state) - 0.5 * PI).abs() < 1.0e-6);

    let folded = Beat {
        phase_bpm: 121.2,
        ..on_the_beat
    };
    synced.lock_phase(&locked, &mut state, &folded);
    assert!((synced.rate_hz - 2.02).abs() < 1.0e-6, "the phase tempo");
}

/// Phase reads as the instrument Vibrato's: 270, the default, is the low point on the beat, as
/// without the row; 90 puts the top there and 0 the middle rising, and a Phase edit glides onto
/// the new grid instead of jumping.
#[test]
fn a_locked_lfo_sits_its_phase_on_the_beat() {
    let on_the_beat = Beat {
        pulse: 48.0,
        ..Beat::DEFAULT
    };
    let locked_at = |phase: Option<f32>| {
        let mut values = vec![("rateMode", json!(1)), ("ratePulses", json!(24))];
        values.extend(phase.map(|phase| ("phaseDeg", json!(phase))));
        let params = params("tremolo", &values);
        let mut state = FxBusState::Tremolo { phase: 1.0 };
        SyncedRates::resolved(&params, 120.0).lock_phase(&params, &mut state, &on_the_beat);
        tremolo_phase(&state)
    };
    assert_eq!(locked_at(Some(270.0)), locked_at(None));
    assert!((locked_at(None) - 1.5 * PI).abs() < 1.0e-6, "the bottom");
    assert!((locked_at(Some(90.0)) - 0.5 * PI).abs() < 1.0e-6, "the top");
    assert!(locked_at(Some(0.0)).abs() < 1.0e-6, "the middle rising");

    let mut moved = params(
        "tremolo",
        &[("rateMode", json!(1)), ("ratePulses", json!(24))],
    );
    let mut state = FxBusState::Tremolo { phase: 1.0 };
    let mut synced = SyncedRates::resolved(&moved, 120.0);
    synced.lock_phase(&moved, &mut state, &on_the_beat);
    let bottom = tremolo_phase(&state);
    crate::synth::fx_param::apply_fx_param(&mut moved, FxParamId::PhaseDeg, 0.0);
    synced.follow(&moved, &mut state, 120.0, 48_000);
    synced.lock_phase(&moved, &mut state, &on_the_beat);
    assert_eq!(tremolo_phase(&state), bottom, "no jump");
    assert!(synced.rate_hz > 2.0, "it glides ahead onto the new grid");
}

#[test]
fn an_unlocked_or_fixed_lfo_keeps_its_own_phase() {
    for values in [
        vec![("rateMode", json!(1)), ("phaseLock", json!(0))],
        vec![("rateMode", json!(0)), ("phaseLock", json!(1))],
    ] {
        let unlocked = params("tremolo", &values);
        let mut state = FxBusState::Tremolo { phase: 1.0 };
        let mut synced = SyncedRates::resolved(&unlocked, 120.0);
        let rate = synced.rate_hz;
        let tempo = Beat {
            pulse: 7.0,
            phase_bpm: 130.0,
            ..Beat::DEFAULT
        };
        synced.lock_phase(&unlocked, &mut state, &tempo);
        assert_eq!(tremolo_phase(&state), 1.0);
        assert_eq!(synced.rate_hz, rate);
    }
}

#[test]
fn a_clamped_locked_lfo_runs_on_from_where_it_is() {
    let fastest = params(
        "tremolo",
        &[("rateMode", json!(1)), ("ratePulses", json!(2))],
    );
    let mut state = FxBusState::Tremolo { phase: 1.0 };
    let mut synced = SyncedRates::resolved(&fastest, 240.0);
    synced.lock_phase(
        &fastest,
        &mut state,
        &Beat {
            bpm: 240.0,
            phase_bpm: 240.0,
            ..Beat::DEFAULT
        },
    );
    assert_eq!(tremolo_phase(&state), 1.0, "48 Hz is past 40 Hz: no reset");
    assert_eq!(synced.rate_hz, 40.0);
    let in_range = Beat {
        pulse: 3.0,
        ..Beat::DEFAULT
    };
    synced.lock_phase(&fastest, &mut state, &in_range);
    assert_eq!(
        tremolo_phase(&state),
        1.0,
        "back in range, it glides to its grid"
    );
    let gap = 0.5 * PI - 1.0;
    assert!((synced.rate_hz - (24.0 + gap / (2.0 * PI * 0.25))).abs() < 1.0e-4);
    state = FxBusState::Tremolo {
        phase: 0.5 * PI + 0.005,
    };
    synced.lock_phase(&fastest, &mut state, &in_range);
    assert!(
        (tremolo_phase(&state) - 0.5 * PI).abs() < 1.0e-6,
        "caught up"
    );
    assert_eq!(synced.rate_hz, 24.0);
}

#[test]
fn a_kind_has_clock_rows_exactly_when_its_params_carry_a_clock_sync() {
    for kind in FX_KIND_NAMES {
        let mut params = params(kind, &[]);
        let rows = ClockRows::of(ranged_fx_kind(&params));
        let (value_row, mode_row) = match rows {
            ClockRows::Time { ms, mode, .. } => (ms, mode),
            ClockRows::Rate => (FxParamId::RateHz, FxParamId::RateMode),
            ClockRows::Fixed => {
                assert!(clock_sync_mut(&mut params).is_none(), "{kind}");
                continue;
            }
        };
        let (min, max, _) = fx_param_range(ranged_fx_kind(&params), value_row).unwrap();
        for value in [min, max] {
            apply_fx_param(&mut params, value_row, value);
            assert_eq!(
                clock_sync_mut(&mut params).map(|(fixed, _)| fixed),
                Some(value),
                "{kind}: {value_row:?} is the value its clock sync replaces"
            );
        }
        apply_fx_param(&mut params, mode_row, 1.0);
        assert!(
            clock_sync_mut(&mut params).is_some_and(|(_, sync)| sync.is_note()),
            "{kind}: {mode_row:?} sets its clock sync"
        );
    }
}
