use super::super::fx::FxBusState;
use super::*;
use crate::synth::{
    default_synth_config, FxBusConfig, FxBusSlotConfig, FxParamId, InstrumentMixerConfig,
    InstrumentSlotConfig, InstrumentsConfig, MixerConfig, MixerRoute, TempoAnchor,
    DEFAULT_PAN_POSITIONS,
};
use serde_json::{json, Value};
use std::f64::consts::TAU;

const SAMPLE_RATE: u32 = 48_000;
const BLOCK: usize = 256;
const LFO_TYPES: [(&str, u32); 7] = [
    ("tremolo", 12),
    ("vibrato", 24),
    ("chorus", 96),
    ("flanger", 192),
    ("filter_lfo", 96),
    ("wah", 24),
    ("auto_pan", 48),
];

fn config(kind: &str, slot: &[(&str, Value)]) -> InstrumentsConfig {
    InstrumentsConfig {
        instruments: vec![InstrumentSlotConfig {
            fm: None,
            pluck: None,
            drum: None,
            kind: "synth".into(),
            synth: default_synth_config(),
            mixer: Some(InstrumentMixerConfig {
                route: MixerRoute::FxBus(0),
                pan_pos: DEFAULT_PAN_POSITIONS / 2,
                volume: 100.0,
            }),
            vibrato: Default::default(),
            voicing: Default::default(),
        }],
        mixer: Some(MixerConfig {
            buses: vec![FxBusConfig {
                slots: vec![FxBusSlotConfig::Config {
                    kind: kind.into(),
                    params: slot
                        .iter()
                        .map(|(key, value)| (key.to_string(), value.clone()))
                        .collect(),
                }],
                ..FxBusConfig::default()
            }],
            master: None,
        }),
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    }
}

fn render(engine: &mut SynthEngine) -> Vec<f32> {
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    engine.render_interleaved_block(BLOCK, &mut left, &mut right, &mut out);
    out
}

/// A held note through the slot, in blocks.
fn played(kind: &str, slot: &[(&str, Value)]) -> Vec<u32> {
    let mut engine = SynthEngine::new(SAMPLE_RATE);
    engine.set_instruments(config(kind, slot));
    engine.note_on(0, 60, 100, 4_000);
    (0..120)
        .flat_map(|_| render(&mut engine))
        .map(f32::to_bits)
        .collect()
}

fn holding(kind: &str, slot: &[(&str, Value)]) -> SynthEngine {
    let mut engine = SynthEngine::new(SAMPLE_RATE);
    engine.set_instruments(config(kind, slot));
    engine.note_on(0, 60, 100, 60_000);
    engine
}

fn lfo_phase(engine: &SynthEngine) -> f64 {
    match &engine.bus_mix.chains[0].slot_state[0] {
        FxBusState::Tremolo { phase } | FxBusState::ModDelay { phase, .. } => f64::from(*phase),
        _ => panic!("LFO state"),
    }
}

fn phase(engine: &SynthEngine) -> f64 {
    match &engine.bus_mix.chains[0].slot_state[0] {
        FxBusState::Tremolo { phase } => f64::from(*phase),
        _ => panic!("tremolo state"),
    }
}

/// How far `phase` is from where a locked 1/4 Tremolo sits `pulse` clock pulses into the bar, in
/// frames at `bpm`; the bottom of its sine falls on each beat.
fn frames_off_the_beat(phase: f64, pulse: f64, bpm: f64) -> f64 {
    let expected = TAU * ((pulse / 24.0) + 0.75).rem_euclid(1.0);
    let turns = ((phase - expected) / TAU + 0.5).rem_euclid(1.0) - 0.5;
    let beat_frames = 60.0 * f64::from(SAMPLE_RATE) / bpm;
    turns * beat_frames
}

fn locked_quarter() -> [(&'static str, Value); 3] {
    [
        ("rateMode", json!(1)),
        ("ratePulses", json!(24)),
        ("phaseLock", json!(1)),
    ]
}

#[test]
fn an_lfo_slot_with_its_mode_note_and_lock_at_their_defaults_plays_as_one_without_them() {
    for (kind, pulses) in LFO_TYPES {
        let fixed = [("rateHz", json!(3.0))];
        let with_defaults = [
            ("rateHz", json!(3.0)),
            ("rateMode", json!(0)),
            ("ratePulses", json!(pulses)),
            ("phaseLock", json!(1)),
            ("phaseDeg", json!(270)),
        ];
        assert_eq!(played(kind, &fixed), played(kind, &with_defaults), "{kind}");
    }
    let glitch = [("chancePct", json!(60)), ("sliceMs", json!(40))];
    let glitch_defaults = [
        ("chancePct", json!(60)),
        ("sliceMs", json!(40)),
        ("sliceMode", json!(0)),
        ("slicePulses", json!(6)),
    ];
    assert_eq!(
        played("glitch", &glitch),
        played("glitch", &glitch_defaults)
    );
    let duck = [("releaseMs", json!(300))];
    let duck_defaults = [
        ("releaseMs", json!(300)),
        ("releaseMode", json!(0)),
        ("releasePulses", json!(12)),
    ];
    assert_eq!(played("duck", &duck), played("duck", &duck_defaults));
}

#[test]
fn an_unlocked_quarter_note_lfo_at_120_bpm_plays_as_its_2_hz_twin() {
    for (kind, _) in LFO_TYPES {
        let fixed = [("rateHz", json!(2.0))];
        let note = [
            ("rateHz", json!(0.7)),
            ("rateMode", json!(1)),
            ("ratePulses", json!(24)),
            ("phaseLock", json!(0)),
        ];
        assert_eq!(played(kind, &fixed), played(kind, &note), "{kind}");
    }
}

#[test]
fn a_note_slice_and_release_at_120_bpm_play_as_their_ms_twins() {
    let fixed = [("chancePct", json!(60)), ("sliceMs", json!(125))];
    let note = [
        ("chancePct", json!(60)),
        ("sliceMode", json!(1)),
        ("slicePulses", json!(6)),
    ];
    assert_eq!(played("glitch", &fixed), played("glitch", &note), "1/16");
    let fixed = [("releaseMs", json!(250))];
    let note = [("releaseMode", json!(1)), ("releasePulses", json!(12))];
    assert_eq!(played("duck", &fixed), played("duck", &note), "1/8");
}

#[test]
fn a_locked_lfo_sits_on_the_beat_after_start_and_follows_a_tempo_change() {
    let mut engine = holding("tremolo", &locked_quarter());
    for _ in 0..10 {
        render(&mut engine);
    }
    let start = engine.sample_clock + 100;
    engine.with_event_frame_offset(100, |engine| {
        engine.tempo_anchor(TempoAnchor::Snap {
            bpm: 120.0,
            pulse: 0.0,
        });
    });
    render(&mut engine);
    for _ in 0..200 {
        render(&mut engine);
        let pulse = (engine.sample_clock - start) as f64 * 48.0 / f64::from(SAMPLE_RATE);
        let off = frames_off_the_beat(phase(&engine), pulse, 120.0);
        assert!(off.abs() <= 1.0, "{off} frames off at 120 BPM");
    }

    let retime = engine.sample_clock;
    let pulse_at_retime = (retime - start) as f64 * 48.0 / f64::from(SAMPLE_RATE);
    engine.tempo_anchor(TempoAnchor::Tempo { bpm: 100.0 });
    for _ in 0..300 {
        render(&mut engine);
        let pulse = pulse_at_retime + (engine.sample_clock - retime) as f64 * 40.0 / 48_000.0;
        let off = frames_off_the_beat(phase(&engine), pulse, 100.0);
        assert!(off.abs() <= 1.0, "{off} frames off at 100 BPM");
    }
}

#[test]
fn a_locked_lfo_keeps_running_while_stopped_and_snaps_on_start() {
    let mut engine = holding("tremolo", &locked_quarter());
    // The note's first frames are silent, and an idle chain leaves its LFO where it is until the
    // next block.
    render(&mut engine);
    let mut previous = phase(&engine);
    for _ in 0..50 {
        render(&mut engine);
        let pulse = engine.sample_clock as f64 * 48.0 / f64::from(SAMPLE_RATE);
        assert!(frames_off_the_beat(phase(&engine), pulse, 120.0).abs() <= 1.0);
        assert_ne!(phase(&engine), previous, "no transport, still moving");
        previous = phase(&engine);
    }
    let start = engine.sample_clock;
    engine.tempo_anchor(TempoAnchor::Snap {
        bpm: 120.0,
        pulse: 7.0,
    });
    for _ in 0..20 {
        render(&mut engine);
        let pulse = 7.0 + (engine.sample_clock - start) as f64 * 48.0 / f64::from(SAMPLE_RATE);
        assert!(frames_off_the_beat(phase(&engine), pulse, 120.0).abs() <= 1.0);
    }
}

#[test]
fn a_load_lands_a_locked_lfo_on_the_beat() {
    let mut engine = holding("tremolo", &[("rateHz", json!(1.3))]);
    for _ in 0..7 {
        render(&mut engine);
    }
    engine.set_instruments(config("tremolo", &locked_quarter()));
    render(&mut engine);
    let pulse = engine.sample_clock as f64 * 48.0 / f64::from(SAMPLE_RATE);
    assert!(frames_off_the_beat(phase(&engine), pulse, 120.0).abs() <= 1.0);
}

/// A load that keeps the slot but moves its locked note lands it on the new note's grid at once.
#[test]
fn a_load_moving_a_locked_note_lands_on_its_new_grid_at_once() {
    let mut engine = holding("tremolo", &locked_quarter());
    for _ in 0..7 {
        render(&mut engine);
    }
    let half = [
        ("rateMode", json!(1)),
        ("ratePulses", json!(48)),
        ("phaseLock", json!(1)),
    ];
    engine.set_instruments(config("tremolo", &half));
    render(&mut engine);
    let pulse = engine.sample_clock as f64 * 48.0 / f64::from(SAMPLE_RATE);
    let expected = TAU * ((pulse / 48.0) + 0.75).rem_euclid(1.0);
    let off = (phase(&engine) - expected).rem_euclid(TAU);
    assert!(off.min(TAU - off) < 1.0e-3, "{off} rad off the 1/2 grid");
}

#[test]
fn a_clamped_locked_lfo_only_advances_and_glides_back_once_in_range() {
    let fastest = [
        ("rateMode", json!(1)),
        ("ratePulses", json!(2)),
        ("phaseLock", json!(1)),
    ];
    let mut engine = holding("tremolo", &fastest);
    engine.tempo_anchor(TempoAnchor::Snap {
        bpm: 240.0,
        pulse: 0.0,
    });
    render(&mut engine);
    let block_turns = BLOCK as f64 / f64::from(SAMPLE_RATE);
    for _ in 0..40 {
        let before = phase(&engine);
        render(&mut engine);
        let advanced = (phase(&engine) - before - TAU * 40.0 * block_turns).rem_euclid(TAU);
        let advanced = advanced.min(TAU - advanced);
        assert!(advanced < 1.0e-3, "48 Hz is past 40 Hz: {advanced} rad off");
    }
    let back = engine.sample_clock;
    let pulse_at_back = back as f64 * 96.0 / f64::from(SAMPLE_RATE);
    engine.tempo_anchor(TempoAnchor::Tempo { bpm: 120.0 });
    // Back at 24 Hz it glides to its grid at no more than 2 Hz off its rate.
    let largest_glide = TAU * 2.0 * block_turns + 1.0e-4;
    for _ in 0..400 {
        let before = phase(&engine);
        render(&mut engine);
        let off_rate = (phase(&engine) - before - TAU * 24.0 * block_turns).rem_euclid(TAU);
        let off_rate = off_rate.min(TAU - off_rate);
        assert!(off_rate <= largest_glide, "{off_rate} rad off its rate");
    }
    let pulse = pulse_at_back + (engine.sample_clock - back) as f64 * 48.0 / 48_000.0;
    let expected = TAU * ((pulse / 2.0) + 0.75).rem_euclid(1.0);
    let off = (phase(&engine) - expected).rem_euclid(TAU);
    let off = off.min(TAU - off);
    assert!(
        off < 1.0e-3,
        "24 Hz at 120 BPM is back on its grid: {off} rad off"
    );
}

#[test]
fn a_locked_tremolo_under_a_tempo_sweep_never_steps() {
    let unmodulated_step = |engine: &mut SynthEngine| {
        let mut largest = 0.0_f64;
        let mut last = phase(engine);
        for _ in 0..200 {
            render(engine);
            let step = (phase(engine) - last).rem_euclid(TAU);
            largest = largest.max(step);
            last = phase(engine);
        }
        largest
    };
    let mut steady = holding("tremolo", &locked_quarter());
    let steady_step = unmodulated_step(&mut steady);
    let mut swept = holding("tremolo", &locked_quarter());
    let mut largest = 0.0_f64;
    let mut last = phase(&swept);
    for block in 0..200 {
        let bpm = 120.0 + 6.0 * (block as f32 * 0.05).sin();
        swept.tempo_anchor(TempoAnchor::Tempo { bpm });
        render(&mut swept);
        let step = (phase(&swept) - last).rem_euclid(TAU);
        largest = largest.max(step);
        last = phase(&swept);
    }
    assert!(
        largest <= steady_step * 1.06,
        "{largest} rad per block against {steady_step}"
    );
}

/// A Rate Note, Phase Lock, Phase or Rate Mode change while a locked Tremolo, Chorus or Flanger
/// plays glides it to its new grid: no block moves its phase more than its rate plus the 2 Hz
/// glide, so its gain or delay read never steps, and it ends on the grid.
#[test]
fn a_locked_lfo_glides_to_its_grid_after_a_note_lock_phase_or_mode_change() {
    let block_turns = BLOCK as f64 / f64::from(SAMPLE_RATE);
    let largest_step = TAU * (2.0 + 2.0) * block_turns + 1.0e-4;
    let changes = [
        (FxParamId::RatePulses, 48.0),
        (FxParamId::PhaseLock, 0.0),
        (FxParamId::PhaseLock, 1.0),
        (FxParamId::PhaseDeg, 90.0),
        (FxParamId::PhaseDeg, 270.0),
        (FxParamId::RateMode, 0.0),
        (FxParamId::RateMode, 1.0),
        (FxParamId::RatePulses, 24.0),
    ];
    for kind in ["tremolo", "chorus", "flanger"] {
        let mut engine = holding(
            kind,
            &[
                ("rateHz", json!(1.3)),
                ("rateMode", json!(1)),
                ("ratePulses", json!(24)),
            ],
        );
        for _ in 0..20 {
            render(&mut engine);
        }
        let mut largest = 0.0_f64;
        for (id, value) in changes {
            engine.set_fx_bus_param(0, 0, id, value);
            for _ in 0..61 {
                let before = lfo_phase(&engine);
                render(&mut engine);
                let step = (lfo_phase(&engine) - before).rem_euclid(TAU);
                largest = largest.max(step.min(TAU - step));
            }
        }
        assert!(
            largest <= largest_step,
            "{kind}: {largest} rad in one block"
        );
        for _ in 0..400 {
            render(&mut engine);
        }
        let pulse = engine.sample_clock as f64 * 48.0 / f64::from(SAMPLE_RATE);
        let expected = TAU * ((pulse / 24.0) + 0.75).rem_euclid(1.0);
        let off = (lfo_phase(&engine) - expected).rem_euclid(TAU);
        assert!(
            off.min(TAU - off) < 1.0e-3,
            "{kind}: {off} rad off its grid"
        );
    }
}

/// A slow locked LFO (2/1 and 8/1 at 120 BPM) whose Phase edit leaves it most of half a wave
/// behind its grid lands there within about a second and a half instead of halting until the grid
/// comes round, and no block moves it faster than 4 Hz.
#[test]
fn a_slow_locked_lfo_far_behind_its_grid_lands_within_a_second_and_a_half() {
    let block_seconds = BLOCK as f64 / f64::from(SAMPLE_RATE);
    for pulses in [192_u32, 768] {
        let mut engine = holding(
            "tremolo",
            &[("rateMode", json!(1)), ("ratePulses", json!(pulses))],
        );
        for _ in 0..20 {
            render(&mut engine);
        }
        engine.set_fx_bus_param(0, 0, FxParamId::PhaseDeg, 100.0);
        let mut largest = 0.0_f64;
        for _ in 0..(1.65 / block_seconds) as usize {
            let before = lfo_phase(&engine);
            render(&mut engine);
            largest = largest.max((lfo_phase(&engine) - before).rem_euclid(TAU));
        }
        assert!(
            largest <= TAU * 4.0 * block_seconds + 1.0e-4,
            "{pulses}: {largest} rad in one block"
        );
        let pulse = engine.sample_clock as f64 * 48.0 / f64::from(SAMPLE_RATE);
        let expected = TAU * ((pulse / f64::from(pulses)) + 100.0 / 360.0).rem_euclid(1.0);
        let off = (lfo_phase(&engine) - expected).rem_euclid(TAU);
        assert!(
            off.min(TAU - off) < 1.0e-3,
            "{pulses}: {off} rad off its grid"
        );
    }
}
