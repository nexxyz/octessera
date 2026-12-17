use super::*;

/// A type's rows, as (key, min, max).
type Rows = &'static [(&'static str, f64, f64)];

/// Every Play FX type's rows as (key, min, max), from the ranges the Play page spec gives them,
/// the tempo-synced rows with the tempo range too: Rate Note `1/32T..1/4`, Time Note
/// `1/16T..1/2`, the sweeps' Sweep In and Out `1/32T..1/1` (HP Riser's Sweep In to `4/1`), Tape
/// Stop's `1/16..1/1` and Reverse's Length `1/32T..1/4` in pulses at 24 PPQN. Every type with a
/// Mode comes in each Mode.
const RANGES: [(&str, Rows); 18] = [
    (
        "stutter",
        &[("rateHz", 1.0, 32.0), ("depthPct", 0.0, 100.0)],
    ),
    (
        "stutter",
        &[
            ("ratePulses", 2.0, 24.0),
            ("depthPct", 0.0, 100.0),
            ("tempoBpm", 40.0, 240.0),
        ],
    ),
    (
        "freeze",
        &[("releaseMs", 10.0, 5_000.0), ("mixPct", 0.0, 100.0)],
    ),
    (
        "filter_sweep",
        &[
            ("cutoffPct", 0.0, 100.0),
            ("resonancePct", 0.0, 100.0),
            ("sweepInMs", 10.0, 3_000.0),
            ("sweepOutMs", 10.0, 3_000.0),
        ],
    ),
    (
        "filter_sweep",
        &[
            ("cutoffPct", 0.0, 100.0),
            ("resonancePct", 0.0, 100.0),
            ("sweepInPulses", 2.0, 96.0),
            ("sweepOutPulses", 2.0, 96.0),
            ("tempoBpm", 40.0, 240.0),
        ],
    ),
    (
        "pitch_shift",
        &[
            ("semitones", -24.0, 24.0),
            ("cents", -100.0, 100.0),
            ("slideInMs", 10.0, 3_000.0),
            ("slideOutMs", 10.0, 3_000.0),
            ("mixPct", 0.0, 100.0),
        ],
    ),
    (
        "tape_stop",
        &[("stopMs", 50.0, 2_000.0), ("startMs", 10.0, 2_000.0)],
    ),
    (
        "tape_stop",
        &[
            ("stopPulses", 6.0, 96.0),
            ("startPulses", 6.0, 96.0),
            ("tempoBpm", 40.0, 240.0),
        ],
    ),
    (
        "reverse",
        &[("lengthMs", 50.0, 1_000.0), ("mixPct", 0.0, 100.0)],
    ),
    (
        "reverse",
        &[
            ("lengthPulses", 2.0, 24.0),
            ("mixPct", 0.0, 100.0),
            ("tempoBpm", 40.0, 240.0),
        ],
    ),
    (
        "trance_gate",
        &[
            ("ratePulses", 2.0, 24.0),
            ("depthPct", 0.0, 100.0),
            ("smoothPct", 0.0, 100.0),
            ("tempoBpm", 40.0, 240.0),
        ],
    ),
    (
        "trance_gate",
        &[
            ("rateHz", 1.0, 32.0),
            ("depthPct", 0.0, 100.0),
            ("smoothPct", 0.0, 100.0),
        ],
    ),
    (
        "dub_throw",
        &[
            ("timePulses", 4.0, 48.0),
            ("feedbackPct", 0.0, 90.0),
            ("mixPct", 0.0, 100.0),
            ("tempoBpm", 40.0, 240.0),
        ],
    ),
    (
        "dub_throw",
        &[
            ("delayMs", 50.0, 2_000.0),
            ("feedbackPct", 0.0, 90.0),
            ("mixPct", 0.0, 100.0),
        ],
    ),
    (
        "wash",
        &[
            ("sizePct", 0.0, 100.0),
            ("mixPct", 0.0, 100.0),
            ("releaseMs", 100.0, 8_000.0),
        ],
    ),
    (
        "hp_riser",
        &[
            ("cutoffPct", 0.0, 100.0),
            ("resonancePct", 0.0, 100.0),
            ("sweepInMs", 10.0, 8_000.0),
            ("sweepOutMs", 10.0, 3_000.0),
        ],
    ),
    (
        "hp_riser",
        &[
            ("cutoffPct", 0.0, 100.0),
            ("resonancePct", 0.0, 100.0),
            ("sweepInPulses", 2.0, 384.0),
            ("sweepOutPulses", 2.0, 96.0),
            ("tempoBpm", 40.0, 240.0),
        ],
    ),
    (
        "crush",
        &[
            ("bits", 1.0, 16.0),
            ("rateDiv", 1.0, 32.0),
            ("mixPct", 0.0, 100.0),
        ],
    ),
];

/// The longest sweep the ranges below reach that rings through the tone: the shortest note row,
/// a 1/32T, at the slowest tempo, 40 BPM. The ms rows' shortest is 10 ms.
const FAST_SWEEP_MS: f32 = 2.0 * 2_500.0 / 40.0;

/// How far a filter sweep at full Res may step past the held steps, at press and at release,
/// over a fast Sweep In or Out, at most `FAST_SWEEP_MS`: as its cutoff passes the 220 Hz tone the
/// filter rings, by up to its resonance gain, a Q of 12 for `filter_sweep` and about 8 for
/// `hp_riser`. A sweep that never crosses the tone, or a slower one, gets no more room, nor does
/// the removal.
fn ring_gains(fx_type: &str, params: &BTreeMap<String, Value>) -> [f32; 2] {
    let at = |key: &str| params.get(key).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let cutoff = at("cutoffPct") / 100.0;
    let (crosses, gain) = match fx_type {
        "filter_sweep" => (120.0 * (8_000.0_f32 / 120.0).powf(cutoff) < 220.0, 12.0),
        "hp_riser" => (80.0 * 100.0_f32.powf(cutoff) > 220.0, 8.0),
        _ => (false, 1.0),
    };
    let rings = |ms: &str, pulses: &str| {
        let len_ms = if params.contains_key(ms) {
            at(ms)
        } else {
            at(pulses) * 2_500.0 / at("tempoBpm")
        };
        let fast = len_ms <= FAST_SWEEP_MS;
        if crosses && at("resonancePct") == 100.0 && fast {
            gain
        } else {
            1.0
        }
    };
    [
        rings("sweepInMs", "sweepInPulses"),
        rings("sweepOutMs", "sweepOutPulses"),
    ]
}

/// Every Play FX type at every corner of its rows' ranges, each row at its min or its max, sounds
/// only finite samples, steps no further at press, release and removal than while held but for
/// a resonant sweep's ring through the tone, leaves
/// the signal untouched once removed and allocates nothing.
#[test]
fn every_type_holds_its_render_properties_at_the_ends_of_every_range() {
    for (fx_type, rows) in RANGES {
        for corner in 0..1_u32 << rows.len() {
            let ends = rows
                .iter()
                .enumerate()
                .map(|(row, (key, min, max))| {
                    let end = if corner >> row & 1 == 0 { *min } else { *max };
                    (*key, end)
                })
                .collect::<Vec<_>>();
            let params = params(&ends);
            assert_bounded_steps(fx_type, &params, ring_gains(fx_type, &params));
            assert_untouched_after_removal(fx_type, &params);
            assert_allocation_free(fx_type, &params, 31 * FRAMES);
        }
    }
}
