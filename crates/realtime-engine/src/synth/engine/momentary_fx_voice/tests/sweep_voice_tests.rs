use super::super::super::prepare_momentary_fx_start_with_epoch;
use super::*;

/// The cutoff and Q each sweep voice hands its filter every 1000th frame, through a hold, a
/// retarget and a release. Q only adds and multiplies, so its bits are pinned; the cutoff goes
/// through `powf`, `log2` and `exp2`, whose last bit may differ between C libraries, so it may be
/// one ulp off.
fn filter_trace(fx_type: &str) -> Vec<(f32, f32)> {
    let first = params(&[
        ("cutoffPct", 20.0),
        ("resonancePct", 60.0),
        ("sweepInMs", 50.0),
        ("sweepOutMs", 80.0),
    ]);
    let next = params(&[
        ("cutoffPct", 70.0),
        ("resonancePct", 30.0),
        ("sweepInMs", 60.0),
        ("sweepOutMs", 80.0),
    ]);
    let mut states = vec![
        prepare_momentary_fx_start_with_epoch(
            "sweep".into(),
            1,
            fx_type.into(),
            first,
            TARGET,
            RATE,
        )
        .expect("sweep start")
        .state,
    ];
    let mut retired: Retired = std::array::from_fn(|_| None);
    let mut trace = Vec::new();
    for frame in 0..9_000 {
        match frame {
            3_000 => {
                let update = prepare_voice_update(states[0].kind, 1, &next, RATE);
                let _ = states[0].voice.apply_update(update);
            }
            6_000 => {
                states[0].stop();
            }
            _ => {}
        }
        let _ = process_momentary_fx_states(&mut states, TARGET, 0.1, 0.1, Some(&mut retired));
        if frame % 1_000 == 999 {
            let filter = match &states[0].voice {
                MomentaryFxVoice::FilterSweep(voice) => voice.filt_l,
                MomentaryFxVoice::HpRiser(voice) => voice.filt_l,
                _ => panic!("sweep voice"),
            };
            trace.push(filter.prepared_cutoff_and_q());
        }
    }
    trace
}

fn assert_trace(fx_type: &str, expected: &[(f32, f32)]) {
    let trace = filter_trace(fx_type);
    assert_eq!(trace.len(), expected.len(), "{fx_type}");
    for (index, ((cutoff, q), (want_cutoff, want_q))) in trace.iter().zip(expected).enumerate() {
        let ulps = (cutoff.to_bits() as i64 - want_cutoff.to_bits() as i64).abs();
        assert!(
            ulps <= 1,
            "{fx_type} cutoff {index}: {cutoff} vs {want_cutoff}"
        );
        assert_eq!(
            q.to_bits(),
            want_q.to_bits(),
            "{fx_type} q {index}: {q} vs {want_q}"
        );
    }
}

/// Pinned from the voices at origin/main 664cfa447.
#[test]
fn filter_sweep_hands_its_filter_the_pinned_cutoff_and_q() {
    assert_trace(
        "filter_sweep",
        &[
            (3367.0745, 7.4),
            (566.802, 7.4),
            (277.94763, 7.4),
            (576.2569, 6.2020745),
            (1194.6919, 5.0041995),
            (2269.433, 3.95),
            (3999.7854, 3.95),
            (7049.463, 3.95),
            (12424.397, 3.95),
        ],
    );
}

/// Pinned from the voices at origin/main 664cfa447.
#[test]
fn hp_riser_hands_its_filter_the_pinned_cutoff_and_q() {
    assert_trace(
        "hp_riser",
        &[
            (52.30637, 2.5321052),
            (136.80533, 4.357208),
            (200.9509, 5.0871067),
            (447.00742, 4.3266845),
            (994.317, 3.5662942),
            (2009.5088, 2.897107),
            (604.96204, 2.326803),
            (182.12364, 1.7564993),
            (54.828262, 1.1861954),
        ],
    );
}
