use super::*;
use crate::synth::{GlideUnisonParamId, SampleBuffer};

const RATE: u32 = 48_000;
const BLOCK: usize = 128;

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

fn engine_for(kind: &str) -> SynthEngine {
    let mut engine = SynthEngine::new(RATE);
    engine.set_instruments(InstrumentsConfig {
        instruments: vec![slot_config(kind)],
        mixer: None,
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
    if kind == "sampler" {
        let mut bank = SampleBankConfig::default();
        bank.slots[0].buffer = Some(SampleBuffer {
            samples: (0..RATE as usize * 2)
                .map(|frame| (std::f32::consts::TAU * 220.0 * frame as f32 / RATE as f32).sin())
                .collect::<Vec<_>>()
                .into(),
            channels: 1,
            sample_rate: RATE,
        });
        engine.set_sample_banks(vec![bank]);
    }
    engine
}

fn set(engine: &mut SynthEngine, params: &[(GlideUnisonParamId, f32)]) {
    for (param, value) in params {
        assert_ne!(
            engine.set_glide_unison_param(0, *param, *value),
            crate::synth::ScalarMutation::Rejected
        );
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

fn play_chord(engine: &mut SynthEngine, kind: &str) {
    for (tile, cents) in [(0, 0), (1, 400), (2, 700)] {
        match kind {
            "drum" => engine.tile_hit(0, 4, tile, cents, 110),
            "sampler" => engine.tile_hit(0, 0, tile, cents, 110),
            _ => engine.note_on(0, 60 + (cents / 100) as u8, 110, 2_000),
        }
    }
}

/// Glide Time 0 and one Unison voice (with Legato and a wide Detune set) render bit for bit as a
/// slot that never touched them. (On the commit that added them, the plain renders also matched
/// those of the commit before Vibrato, 20fdd0653.)
#[test]
fn glide_time_zero_and_one_unison_voice_render_every_voice_type_as_plain() {
    for kind in ["synth", "fm", "pluck", "drum", "sampler"] {
        let chords = |engine: &mut SynthEngine| {
            play_chord(engine, kind);
            let mut rendered = render(engine, 100);
            play_chord(engine, kind);
            rendered.extend(render(engine, 100));
            rendered
        };
        let mut engine = engine_for(kind);
        set(
            &mut engine,
            &[
                (GlideUnisonParamId::GlideTimeMs, 0.0),
                (GlideUnisonParamId::GlideLegato, 1.0),
                (GlideUnisonParamId::UnisonVoices, 1.0),
                (GlideUnisonParamId::UnisonDetuneCents, 50.0),
            ],
        );
        let rendered = chords(&mut engine);
        let plain = chords(&mut engine_for(kind));
        assert!(
            plain.iter().any(|sample| *sample != 0.0),
            "{kind} is silent"
        );
        assert_eq!(plain.len(), rendered.len(), "{kind}");
        assert!(
            plain
                .iter()
                .zip(&rendered)
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "{kind}"
        );
    }
}

/// Each sounding synth voice's pitch offset this block, by note, lowest lane first.
fn voice_offsets(engine: &mut SynthEngine) -> Vec<(u8, f32)> {
    let lanes = engine.synth_voice_pool.slot_lanes(0).unwrap().to_vec();
    lanes
        .into_iter()
        .filter_map(|lane| {
            let voice = engine.synth_voice_pool.lane(lane)?;
            (voice.active && !voice.declick.is_fading()).then_some((voice.midi_note, voice.bend_st))
        })
        .collect()
}

/// Plays `chords` 200 ms apart on a Synth with 100 ms of glide and returns, for the last chord,
/// each note's offset in its first block.
fn last_chord_offsets(chords: &[&[u8]], legato: bool, hold_ms: u32) -> Vec<(u8, f32)> {
    let mut engine = engine_for("synth");
    set(
        &mut engine,
        &[
            (GlideUnisonParamId::GlideTimeMs, 100.0),
            (GlideUnisonParamId::GlideLegato, f32::from(u8::from(legato))),
        ],
    );
    for (index, chord) in chords.iter().enumerate() {
        for note in *chord {
            engine.note_on(0, *note, 110, hold_ms);
        }
        if index + 1 < chords.len() {
            render(&mut engine, 75);
        }
    }
    render(&mut engine, 1);
    let started = chords.last().unwrap();
    let mut offsets: Vec<_> = voice_offsets(&mut engine)
        .into_iter()
        .filter(|(note, _)| started.contains(note))
        .collect();
    offsets.sort_by_key(|(note, _)| *note);
    offsets
}

#[test]
fn a_glide_slides_linearly_in_semitones_from_the_previous_note_over_glide_time() {
    for kind in ["synth", "fm", "pluck"] {
        let mut engine = engine_for(kind);
        set(&mut engine, &[(GlideUnisonParamId::GlideTimeMs, 250.0)]);
        engine.note_on(0, 60, 110, 100);
        render(&mut engine, 50);
        engine.note_on(0, 72, 110, 2_000);
        let total = 0.25 * RATE as f32;
        for block in 0..120 {
            render(&mut engine, 1);
            let (_, offset) = voice_offsets(&mut engine)
                .into_iter()
                .find(|(note, _)| *note == 72)
                .unwrap();
            let expected = (-12.0 * (1.0 - (block * BLOCK) as f32 / total)).min(0.0);
            assert!((offset - expected).abs() < 1e-4, "{kind} {block}: {offset}");
        }
    }
}

#[test]
fn a_melody_glides_from_note_to_note() {
    assert_eq!(
        last_chord_offsets(&[&[60], &[67], &[64]], false, 100),
        [(64, 3.0)]
    );
}

#[test]
fn two_notes_to_three_match_by_pitch_order_and_the_extra_takes_the_nearest() {
    assert_eq!(
        last_chord_offsets(&[&[60, 67], &[72, 62, 65]], false, 100),
        [(62, -2.0), (65, 2.0), (72, -5.0)]
    );
}

#[test]
fn three_notes_to_one_glides_from_the_nearest() {
    assert_eq!(
        last_chord_offsets(&[&[60, 64, 67], &[66]], false, 100),
        [(66, 1.0)]
    );
}

#[test]
fn legato_glides_only_from_a_held_note_and_always_also_from_a_detached_one() {
    assert_eq!(last_chord_offsets(&[&[60], &[64]], true, 100), [(64, 0.0)]);
    assert_eq!(
        last_chord_offsets(&[&[60], &[64]], true, 1_000)
            .into_iter()
            .filter(|(note, _)| *note == 64)
            .collect::<Vec<_>>(),
        [(64, -4.0)]
    );
    assert_eq!(
        last_chord_offsets(&[&[60], &[64]], false, 100),
        [(64, -4.0)]
    );
}

#[test]
fn notes_on_different_frames_of_one_block_are_separate_chords() {
    let mut engine = engine_for("synth");
    set(&mut engine, &[(GlideUnisonParamId::GlideTimeMs, 100.0)]);
    engine.note_on(0, 60, 110, 100);
    engine.with_event_frame_offset(64, |engine| engine.note_on(0, 65, 110, 100));
    render(&mut engine, 1);
    let offsets = voice_offsets(&mut engine);
    assert!(offsets.contains(&(60, 0.0)), "{offsets:?}");
    assert!(offsets.contains(&(65, -5.0)), "{offsets:?}");
}

#[test]
fn stop_forgets_the_previous_chord() {
    let mut engine = engine_for("synth");
    set(&mut engine, &[(GlideUnisonParamId::GlideTimeMs, 100.0)]);
    engine.note_on(0, 60, 110, 100);
    render(&mut engine, 75);
    engine.all_notes_off();
    render(&mut engine, 75);
    engine.note_on(0, 64, 110, 100);
    render(&mut engine, 1);
    assert!(voice_offsets(&mut engine).contains(&(64, 0.0)));
}

#[test]
fn a_sampler_hit_glides_from_the_previous_hit_pitch() {
    let mut engine = engine_for("sampler");
    set(&mut engine, &[(GlideUnisonParamId::GlideTimeMs, 100.0)]);
    engine.tile_hit(0, 0, 0, 0, 110);
    render(&mut engine, 75);
    engine.tile_hit(0, 0, 1, 700, 110);
    render(&mut engine, 1);
    let lanes = engine.sample_voice_pool.slot_lanes(0).unwrap().to_vec();
    let ratio = lanes
        .into_iter()
        .filter_map(|lane| engine.sample_voice_pool.lane(lane))
        .find(|voice| voice.tile == Some(1))
        .map(|voice| voice.bent_step() / voice.step)
        .unwrap();
    assert!((ratio - (-7.0_f64 / 12.0).exp2()).abs() < 1e-6, "{ratio}");
}

#[test]
fn a_sample_hit_inside_a_block_glides_over_its_audible_frames_only() {
    const OFFSET: usize = 100;
    let mut engine = engine_for("sampler");
    set(&mut engine, &[(GlideUnisonParamId::GlideTimeMs, 100.0)]);
    engine.tile_hit(0, 0, 0, 0, 110);
    render(&mut engine, 75);
    engine.with_event_frame_offset(OFFSET as u32, |engine| engine.tile_hit(0, 0, 1, 700, 110));
    let mut bends = Vec::new();
    for _ in 0..2 {
        render(&mut engine, 1);
        let lanes = engine.sample_voice_pool.slot_lanes(0).unwrap().to_vec();
        let lane = lanes
            .into_iter()
            .find(|lane| engine.sample_voice_pool.lane(*lane).unwrap().tile == Some(1))
            .unwrap();
        bends.push(engine.sample_voice_pool.lane(lane).unwrap().bend_st);
    }
    let total = RATE as f32 / 10.0;
    assert_eq!(
        bends[0], -7.0,
        "the first audible frame starts at the previous pitch"
    );
    let expected = -7.0 * (total - (BLOCK - OFFSET) as f32) / total;
    assert!((bends[1] - expected).abs() < 1e-5, "{bends:?} {expected}");
}

#[test]
fn unison_copies_sit_evenly_over_the_detune_at_distinct_phases() {
    for kind in ["synth", "fm", "pluck"] {
        let mut engine = engine_for(kind);
        set(
            &mut engine,
            &[
                (GlideUnisonParamId::UnisonVoices, 4.0),
                (GlideUnisonParamId::UnisonDetuneCents, 12.0),
            ],
        );
        engine.note_on(0, 69, 110, 2_000);
        let lanes = engine.synth_voice_pool.slot_lanes(0).unwrap().to_vec();
        let voices: Vec<_> = lanes
            .iter()
            .map(|lane| *engine.synth_voice_pool.lane(*lane).unwrap())
            .collect();
        assert_eq!(voices.len(), 4, "{kind}");
        let mut cents: Vec<f32> = voices
            .iter()
            .map(|voice| 1200.0 * (voice.freq_hz / 440.0).log2())
            .collect();
        cents.sort_by(f32::total_cmp);
        for (cents, expected) in cents.iter().zip([-6.0, -2.0, 2.0, 6.0]) {
            assert!((cents - expected).abs() < 1e-3, "{kind}: {cents}");
        }
        let group = voices[0].unison_group;
        assert!(group != 0 && voices.iter().all(|voice| voice.unison_group == group));
        let mut phases: Vec<f32> = voices.iter().map(|voice| voice.phase1).collect();
        phases.sort_by(f32::total_cmp);
        phases.dedup();
        assert_eq!(phases.len(), 4, "{kind}");
        assert!(render(&mut engine, 20)
            .iter()
            .all(|sample| sample.is_finite()));
    }
}

#[test]
fn a_steal_takes_a_notes_copies_together_and_leaves_no_orphan() {
    let mut engine = engine_for("synth");
    set(&mut engine, &[(GlideUnisonParamId::UnisonVoices, 4.0)]);
    for note in [60, 64, 67] {
        engine.note_on(0, note, 110, 5_000);
        render(&mut engine, 20);
    }
    let lanes = engine.synth_voice_pool.slot_lanes(0).unwrap().to_vec();
    let voices: Vec<_> = lanes
        .iter()
        .filter_map(|lane| engine.synth_voice_pool.lane(*lane).copied())
        .filter(|voice| voice.active)
        .collect();
    for note in [60, 64, 67] {
        let copies: Vec<_> = voices
            .iter()
            .filter(|voice| voice.midi_note == note)
            .collect();
        let fading = copies
            .iter()
            .filter(|voice| voice.declick.is_fading())
            .count();
        assert!(
            fading == 0 || fading == copies.len(),
            "note {note}: {fading} of {} copies fading",
            copies.len()
        );
    }
    let sounding: Vec<_> = voices
        .iter()
        .filter(|voice| !voice.declick.is_fading())
        .map(|voice| voice.midi_note)
        .collect();
    assert_eq!(sounding.len(), MAX_SYNTH_VOICES_PER_SLOT);
    assert_eq!(sounding.iter().filter(|note| **note == 67).count(), 4);
    assert_eq!(
        [60, 64]
            .iter()
            .filter(|note| sounding.contains(note))
            .count(),
        1,
        "{sounding:?}"
    );
}

#[test]
fn a_new_slot_config_brings_its_glide_and_unison() {
    let mut engine = SynthEngine::new(RATE);
    let mut slot = slot_config("synth");
    slot.voicing.glide = crate::synth::GlideConfig {
        time_ms: 3_000.0,
        mode: crate::synth::GlideMode::Legato,
    };
    slot.voicing.unison = crate::synth::UnisonConfig {
        voices: 3,
        detune_cents: 20.0,
    };
    engine.set_instruments(InstrumentsConfig {
        instruments: vec![slot],
        mixer: None,
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
    assert_eq!(
        engine.voicing[0].glide.time_ms,
        crate::synth::GLIDE_TIME_MS_MAX
    );
    assert_eq!(engine.voicing[0].unison.voices, 3);
    engine.note_on(0, 60, 110, 1_000);
    assert_eq!(engine.synth_voice_pool.slot_lanes(0).unwrap().len(), 3);
}
