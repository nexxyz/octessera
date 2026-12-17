//! Note-rate Vibrato on the tempo clock, rendered through the engine on every voice type.

use super::*;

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
