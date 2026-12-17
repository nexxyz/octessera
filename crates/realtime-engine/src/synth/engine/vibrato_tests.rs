use super::*;
use crate::synth::{SampleBuffer, VibratoParamId};

const RATE: u32 = 48_000;
const BLOCK: usize = 128;
const KINDS: [&str; 5] = ["synth", "fm", "pluck", "drum", "sampler"];

fn slot_config(kind: &str) -> InstrumentSlotConfig {
    serde_json::from_value(serde_json::json!({
        "type": kind,
        "synth": serde_json::to_value(default_synth_config()).unwrap(),
        "fm": serde_json::to_value(FmConfig::default()).unwrap(),
        "pluck": serde_json::to_value(PluckConfig::default()).unwrap(),
        "drum": serde_json::to_value(DrumConfig::default()).unwrap(),
        "mixer": { "route": "direct", "pan": DEFAULT_PAN_POSITIONS / 2, "volume": 100.0 },
    }))
    .unwrap()
}

fn sine_bank() -> SampleBankConfig {
    let mut bank = SampleBankConfig::default();
    bank.slots[0].buffer = Some(SampleBuffer {
        samples: (0..RATE as usize * 2)
            .map(|frame| (std::f32::consts::TAU * 220.0 * frame as f32 / RATE as f32).sin())
            .collect::<Vec<_>>()
            .into(),
        channels: 1,
        sample_rate: RATE,
    });
    bank
}

fn engine_for(kind: &str) -> SynthEngine {
    let mut engine = SynthEngine::new(RATE);
    engine.set_instruments(InstrumentsConfig {
        instruments: vec![slot_config(kind)],
        mixer: None,
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
    if kind == "sampler" {
        engine.set_sample_banks(vec![sine_bank()]);
    }
    engine
}

/// A held C major chord on the slot: notes for the pitched voices, the Low Tom's long hit at
/// three tunes for the kit, and the sine slot at three pitches for the Sampler.
fn play_chord(engine: &mut SynthEngine, kind: &str) {
    for (tile, cents) in [(0, 0), (1, 400), (2, 700)] {
        match kind {
            "drum" => engine.tile_hit(0, 4, tile, cents, 110),
            "sampler" => engine.tile_hit(0, 0, tile, cents, 110),
            _ => engine.note_on(0, 60 + (cents / 100) as u8, 110, 2_000),
        }
    }
}

fn render(engine: &mut SynthEngine, blocks: usize) -> Vec<f32> {
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    let mut rendered = Vec::with_capacity(blocks * BLOCK * 2);
    for _ in 0..blocks {
        engine.render_interleaved_block(BLOCK, &mut left, &mut right, &mut out);
        rendered.extend_from_slice(&out);
    }
    rendered
}

fn set_vibrato(engine: &mut SynthEngine, params: &[(VibratoParamId, f32)]) {
    for (param, value) in params {
        engine.set_vibrato_param(0, *param, *value);
    }
}

fn chord_render(kind: &str, vibrato: &[(VibratoParamId, f32)]) -> Vec<f32> {
    let mut engine = engine_for(kind);
    set_vibrato(&mut engine, vibrato);
    play_chord(&mut engine, kind);
    render(&mut engine, 200)
}

/// Off and Depth 0 render bit for bit as a slot that never touched Vibrato. (On the commit that
/// added it, the plain renders also matched those of the commit before, 20fdd0653.)
#[test]
fn vibrato_off_or_at_depth_zero_renders_every_voice_type_as_plain() {
    for kind in KINDS {
        let plain = chord_render(kind, &[]);
        assert!(
            plain.iter().any(|sample| *sample != 0.0),
            "{kind} is silent"
        );
        let off = chord_render(
            kind,
            &[
                (VibratoParamId::DepthCents, 80.0),
                (VibratoParamId::PhaseDeg, 90.0),
            ],
        );
        let zero = chord_render(
            kind,
            &[
                (VibratoParamId::Enabled, 1.0),
                (VibratoParamId::DepthCents, 0.0),
            ],
        );
        for other in [off, zero] {
            assert_eq!(plain.len(), other.len(), "{kind}");
            assert!(
                plain
                    .iter()
                    .zip(&other)
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "{kind}"
            );
        }
    }
}

#[test]
fn vibrato_moves_every_voice_type() {
    for kind in KINDS {
        let plain = chord_render(kind, &[]);
        let vibrato = chord_render(kind, &[(VibratoParamId::Enabled, 1.0)]);
        assert!(
            plain
                .iter()
                .zip(&vibrato)
                .any(|(a, b)| a.to_bits() != b.to_bits()),
            "{kind}"
        );
        assert!(vibrato.iter().all(|sample| sample.is_finite()), "{kind}");
    }
}

fn first_synth_voice(engine: &mut SynthEngine) -> Voice {
    let lane = engine.synth_voice_pool.slot_lanes(0).unwrap()[0];
    *engine.synth_voice_pool.lane_mut(lane).unwrap()
}

/// The pitch ratio a voice should play `block` blocks in, its LFO read at the block's start.
fn expected_ratio(depth: f32, rate_hz: f32, phase_deg: f32, block: usize) -> f32 {
    let turns = phase_deg / 360.0 + rate_hz * (block * BLOCK) as f32 / RATE as f32;
    (depth / 1200.0 * crate::sine::sin_turns(turns.fract())).exp2()
}

#[test]
fn a_synth_and_an_fm_voice_follow_the_curve_and_fm_keeps_its_ratio() {
    for kind in ["synth", "fm"] {
        let mut engine = engine_for(kind);
        engine.note_on(0, 60, 110, 5_000);
        render(&mut engine, 1);
        let unbent = first_synth_voice(&mut engine);
        let mut engine = engine_for(kind);
        set_vibrato(
            &mut engine,
            &[
                (VibratoParamId::Enabled, 1.0),
                (VibratoParamId::DepthCents, 50.0),
                (VibratoParamId::RateHz, 600.0),
                (VibratoParamId::PhaseDeg, 30.0),
            ],
        );
        engine.note_on(0, 60, 110, 5_000);
        for block in 0..300 {
            render(&mut engine, 1);
            let voice = first_synth_voice(&mut engine);
            let ratio = voice.osc1_inc / unbent.osc1_inc;
            let expected = expected_ratio(50.0, 6.0, 30.0, block);
            assert!(
                (ratio - expected).abs() < 2e-5,
                "{kind} {block}: {ratio} {expected}"
            );
            assert!(
                (voice.osc2_inc / voice.osc1_inc - unbent.osc2_inc / unbent.osc1_inc).abs() < 1e-5,
                "{kind} {block}"
            );
        }
    }
}

#[test]
fn a_drum_hit_and_a_sample_take_the_bent_path_and_return_to_the_unbent_one() {
    let mut engine = engine_for("drum");
    set_vibrato(
        &mut engine,
        &[
            (VibratoParamId::Enabled, 1.0),
            (VibratoParamId::PhaseDeg, 90.0),
        ],
    );
    engine.tile_hit(0, 4, 0, 300, 110);
    render(&mut engine, 1);
    let hit = first_synth_voice(&mut engine);
    assert!((hit.drum.bend_ratio - (20.0_f32 / 1200.0).exp2()).abs() < 1e-5);
    set_vibrato(&mut engine, &[(VibratoParamId::Enabled, 0.0)]);
    render(&mut engine, 1);
    assert_eq!(first_synth_voice(&mut engine).drum.bend_ratio, 1.0);

    let mut engine = engine_for("sampler");
    set_vibrato(
        &mut engine,
        &[
            (VibratoParamId::Enabled, 1.0),
            (VibratoParamId::PhaseDeg, 270.0),
        ],
    );
    engine.tile_hit(0, 0, 0, 0, 110);
    render(&mut engine, 1);
    let lane = engine.sample_voice_pool.slot_lanes(0).unwrap()[0];
    let voice = engine.sample_voice_pool.lane_mut(lane).unwrap();
    assert!((voice.bent_step() / voice.step - (-20.0_f64 / 1200.0).exp2()).abs() < 1e-6);
    set_vibrato(&mut engine, &[(VibratoParamId::Enabled, 0.0)]);
    render(&mut engine, 1);
    let voice = engine.sample_voice_pool.lane_mut(lane).unwrap();
    assert_eq!(voice.bent_step(), voice.step);
}

#[test]
fn a_plucked_voice_retunes_its_string_with_the_vibrato() {
    let mut engine = engine_for("pluck");
    engine.note_on(0, 57, 110, 5_000);
    render(&mut engine, 1);
    let unbent = first_synth_voice(&mut engine).pluck;
    let mut engine = engine_for("pluck");
    set_vibrato(
        &mut engine,
        &[
            (VibratoParamId::Enabled, 1.0),
            (VibratoParamId::DepthCents, 100.0),
        ],
    );
    engine.note_on(0, 57, 110, 5_000);
    let mut lengths = Vec::new();
    for _ in 0..100 {
        render(&mut engine, 1);
        let pluck = first_synth_voice(&mut engine).pluck;
        lengths.push(pluck.delay as f32 + pluck.fraction);
    }
    let straight = unbent.delay as f32 + unbent.fraction;
    let (shortest, longest) = lengths
        .iter()
        .fold((f32::MAX, f32::MIN), |(low, high), length| {
            (low.min(*length), high.max(*length))
        });
    assert!(
        shortest < straight * 0.95 && longest > straight * 1.05,
        "{shortest} {straight} {longest}"
    );
    assert!(
        lengths
            .windows(2)
            .all(|pair| (pair[1] - pair[0]).abs() < straight * 0.01),
        "the string length jumps between blocks: {lengths:?}"
    );
}

#[test]
fn a_new_slot_config_brings_its_vibrato_and_a_note_restarts_at_the_phase() {
    let mut engine = SynthEngine::new(RATE);
    let mut slot = slot_config("synth");
    slot.vibrato = crate::synth::VibratoConfig {
        enabled: true,
        phase_deg: 90.0,
        ..Default::default()
    };
    engine.set_instruments(InstrumentsConfig {
        instruments: vec![slot],
        mixer: None,
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
    assert!(engine.mods[0].vibrato.is_active());
    engine.note_on(0, 60, 110, 5_000);
    render(&mut engine, 1);
    assert!((first_synth_voice(&mut engine).bend_st - 0.2).abs() < 1e-6);
}

#[test]
fn a_sample_hit_inside_a_block_starts_its_vibrato_at_phase_on_its_first_audible_frame() {
    const OFFSET: usize = 100;
    let mut engine = engine_for("sampler");
    set_vibrato(
        &mut engine,
        &[
            (VibratoParamId::Enabled, 1.0),
            (VibratoParamId::DepthCents, 100.0),
            (VibratoParamId::RateHz, 1200.0),
        ],
    );
    engine.with_event_frame_offset(OFFSET as u32, |engine| engine.tile_hit(0, 0, 0, 0, 110));
    let mut bends = Vec::new();
    for _ in 0..3 {
        render(&mut engine, 1);
        let lane = engine.sample_voice_pool.slot_lanes(0).unwrap()[0];
        bends.push(engine.sample_voice_pool.lane_mut(lane).unwrap().bend_st);
    }
    let at = |frames: usize| crate::sine::sin_turns((12.0 * frames as f32 / RATE as f32).fract());
    assert_eq!(bends[0], 0.0, "Phase 0 on the first audible frame");
    assert!((bends[1] - at(BLOCK - OFFSET)).abs() < 1e-5, "{bends:?}");
    assert!(
        (bends[2] - at(2 * BLOCK - OFFSET)).abs() < 1e-5,
        "{bends:?}"
    );
}

#[test]
fn a_high_plucked_note_at_the_widest_fastest_vibrato_stays_finite_and_smooth() {
    let render_note = |vibrato: &[(VibratoParamId, f32)]| {
        let mut engine = engine_for("pluck");
        set_vibrato(&mut engine, vibrato);
        engine.note_on(0, 96, 127, 5_000);
        render(&mut engine, 400)
    };
    let largest_jump = |rendered: &[f32]| {
        rendered
            .iter()
            .step_by(2)
            .collect::<Vec<_>>()
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .fold(0.0_f32, f32::max)
    };
    let plain = render_note(&[]);
    let wobbling = render_note(&[
        (VibratoParamId::Enabled, 1.0),
        (VibratoParamId::DepthCents, 100.0),
        (VibratoParamId::RateHz, 1200.0),
    ]);
    assert!(wobbling.iter().all(|sample| sample.is_finite()));
    assert!(plain.iter().zip(&wobbling).any(|(a, b)| a != b));
    let peak = |rendered: &[f32]| rendered.iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
    assert!(
        peak(&wobbling) <= peak(&plain) * 1.25,
        "{} {}",
        peak(&wobbling),
        peak(&plain)
    );
    assert!(
        largest_jump(&wobbling) <= largest_jump(&plain) * 1.25,
        "{} {}",
        largest_jump(&wobbling),
        largest_jump(&plain)
    );
}

fn renders_match(a: &[f32], b: &[f32]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits())
}

/// A slot saved before Rate Mode, Rate Note and Phase Lock renders as one with them at their
/// defaults, and an unlocked 1/4 at the clock's 120 BPM as Rate 2 Hz, on every voice type.
#[test]
fn hz_mode_and_an_unlocked_note_at_120_render_as_before_on_every_voice_type() {
    let saved = |vibrato: serde_json::Value| {
        serde_json::from_value::<crate::synth::VibratoConfig>(vibrato).unwrap()
    };
    let before = saved(serde_json::json!({ "enabled": true, "depthCents": 60, "rateHz": 200 }));
    let defaults = saved(serde_json::json!({
        "enabled": true, "depthCents": 60, "rateHz": 200,
        "rateMode": 0, "ratePulses": 6, "phaseLock": true,
    }));
    assert_eq!(before, defaults);
    for kind in KINDS {
        let hz = chord_render(
            kind,
            &[
                (VibratoParamId::Enabled, 1.0),
                (VibratoParamId::DepthCents, 60.0),
                (VibratoParamId::RateHz, 200.0),
            ],
        );
        let note = chord_render(
            kind,
            &[
                (VibratoParamId::Enabled, 1.0),
                (VibratoParamId::DepthCents, 60.0),
                (VibratoParamId::RateMode, 1.0),
                (VibratoParamId::RatePulses, 24.0),
                (VibratoParamId::PhaseLock, 0.0),
            ],
        );
        assert!(renders_match(&hz, &note), "{kind}");
    }
}

/// The pitch offset in semitones the slot's first voice plays this block.
fn first_voice_bend(engine: &mut SynthEngine, kind: &str) -> f32 {
    if kind == "sampler" {
        let lane = engine.sample_voice_pool.slot_lanes(0).unwrap()[0];
        engine.sample_voice_pool.lane_mut(lane).unwrap().bend_st
    } else {
        first_synth_voice(engine).bend_st
    }
}

/// A locked 1/4 at the clock's 120 BPM, started late, plays depth x sin(pulse / 24 + Phase) at
/// every block's first frame on every voice type.
#[test]
fn a_locked_note_moves_every_voice_type_on_the_beat() {
    for kind in KINDS {
        let mut engine = engine_for(kind);
        set_vibrato(
            &mut engine,
            &[
                (VibratoParamId::Enabled, 1.0),
                (VibratoParamId::DepthCents, 50.0),
                (VibratoParamId::PhaseDeg, 45.0),
                (VibratoParamId::RateMode, 1.0),
                (VibratoParamId::RatePulses, 24.0),
            ],
        );
        render(&mut engine, 31);
        play_chord(&mut engine, kind);
        for block in 31..131 {
            render(&mut engine, 1);
            let pulse = (block * BLOCK) as f64 * 24.0 * 120.0 / (60.0 * f64::from(RATE));
            let turns = (pulse / 24.0 + 45.0 / 360.0).rem_euclid(1.0) as f32;
            let expected = 0.5 * crate::sine::sin_turns(turns);
            let bend = first_voice_bend(&mut engine, kind);
            assert!(
                (bend - expected).abs() < 1e-4,
                "{kind} block {block}: {bend} vs {expected}"
            );
        }
    }
}

/// A Phase edit sent to the engine while a locked chord sounds eases every voice type onto the
/// new offset: no block moves the pitch further than the glide allows, and it ends on the beat
/// at the new Phase (the drum hit dies away before the glide ends, so it is held to the step).
#[test]
fn a_phase_edit_on_a_held_locked_note_glides_every_voice_type_onto_it() {
    let on_beat = |block: usize, phase_deg: f64| {
        let pulse = (block * BLOCK) as f64 * 24.0 * 120.0 / (60.0 * f64::from(RATE));
        let turns = (pulse / 24.0 + phase_deg / 360.0).rem_euclid(1.0) as f32;
        0.5 * crate::sine::sin_turns(turns)
    };
    // 0.5 semitones at most 2 Hz plus the 2 Hz glide, over one block.
    let most_step = 0.5 * std::f32::consts::TAU * 4.0 * BLOCK as f32 / RATE as f32;
    for kind in KINDS {
        let mut engine = engine_for(kind);
        set_vibrato(
            &mut engine,
            &[
                (VibratoParamId::Enabled, 1.0),
                (VibratoParamId::DepthCents, 50.0),
                (VibratoParamId::RateMode, 1.0),
                (VibratoParamId::RatePulses, 24.0),
            ],
        );
        play_chord(&mut engine, kind);
        render(&mut engine, 50);
        let mut last = first_voice_bend(&mut engine, kind);
        assert!((last - on_beat(49, 0.0)).abs() < 1e-4, "{kind}");
        set_vibrato(&mut engine, &[(VibratoParamId::PhaseDeg, 90.0)]);
        for block in 50..600 {
            render(&mut engine, 1);
            if kind == "drum" && engine.synth_voice_pool.slot_lanes(0).unwrap().is_empty() {
                break;
            }
            let bend = first_voice_bend(&mut engine, kind);
            assert!(
                (bend - last).abs() <= most_step + 1e-4,
                "{kind} block {block}: {last} to {bend}"
            );
            last = bend;
        }
        if kind == "drum" {
            continue;
        }
        assert!(
            (last - on_beat(599, 90.0)).abs() < 1e-4,
            "{kind}: {last} vs {}",
            on_beat(599, 90.0)
        );
    }
}

#[test]
fn locked_synth_notes_started_apart_share_their_pitch_offset_every_block() {
    let mut engine = engine_for("synth");
    set_vibrato(
        &mut engine,
        &[
            (VibratoParamId::Enabled, 1.0),
            (VibratoParamId::DepthCents, 50.0),
            (VibratoParamId::RateMode, 1.0),
            (VibratoParamId::RatePulses, 6.0),
        ],
    );
    engine.note_on(0, 60, 110, 5_000);
    render(&mut engine, 47);
    engine.note_on(0, 64, 110, 5_000);
    for block in 0..200 {
        render(&mut engine, 1);
        let lanes = engine.synth_voice_pool.slot_lanes(0).unwrap().to_vec();
        let [first, second] = lanes[..] else {
            panic!("two voices");
        };
        let bend = |lane| engine.synth_voice_pool.lane(lane).unwrap().bend_st;
        assert_eq!(bend(first).to_bits(), bend(second).to_bits(), "{block}");
    }
}
