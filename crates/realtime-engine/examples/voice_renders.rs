//! Renders every internal voice type with Vibrato, Glide and Unison into the directory given,
//! with single-partial measurement renders under `measure/`.

use realtime_engine::synth::{
    default_synth_config, DrumConfig, DrumParamId, FmConfig, GlideUnisonParamId, InstrumentsConfig,
    PluckConfig, SampleBankConfig, SampleBuffer, SynthEngine, VibratoParamId,
};
use std::io::Write;

const RATE: u32 = 48_000;
const BLOCK: usize = 128;

/// A slot of `kind`; `sine` makes the Synth a single sine, so a measurement hears one partial.
fn engine_for(kind: &str, sine: bool) -> SynthEngine {
    let mut engine = SynthEngine::new(RATE);
    let mut synth = serde_json::to_value(default_synth_config()).unwrap();
    if sine {
        synth["osc1"]["waveform"] = "sine".into();
        synth["osc2"]["levelPct"] = 0.0.into();
        synth["ampEnv"]["sustainPct"] = 100.0.into();
    }
    let slot = serde_json::from_value(serde_json::json!({
        "type": kind,
        "synth": synth,
        "fm": serde_json::to_value(FmConfig::default()).unwrap(),
        "pluck": serde_json::to_value(PluckConfig::default()).unwrap(),
        "drum": serde_json::to_value(DrumConfig::default()).unwrap(),
        "mixer": { "route": "direct", "pan": 16, "volume": 100.0 },
    }))
    .unwrap();
    engine.set_instruments(InstrumentsConfig {
        instruments: vec![slot],
        mixer: None,
        pan_positions: 33,
        master_volume: 100.0,
    });
    if kind == "sampler" {
        let mut bank = SampleBankConfig::default();
        bank.slots[0].buffer = Some(SampleBuffer {
            samples: (0..RATE as usize * 4)
                .map(|frame| {
                    let t = frame as f32 / RATE as f32;
                    0.6 * (std::f32::consts::TAU * 220.0 * t).sin()
                        + 0.2 * (std::f32::consts::TAU * 440.0 * t).sin()
                })
                .collect::<Vec<_>>()
                .into(),
            channels: 1,
            sample_rate: RATE,
        });
        engine.set_sample_banks(vec![bank]);
    }
    if kind == "drum" {
        engine.set_drum_param_typed(0, 4, DrumParamId::DecayMs, 2000.0);
        engine.set_drum_param_typed(0, 4, DrumParamId::NoiseMixPct, 0.0);
    }
    engine
}

fn set(engine: &mut SynthEngine, params: &[(GlideUnisonParamId, f32)]) {
    for (param, value) in params {
        engine.set_glide_unison_param(0, *param, *value);
    }
}

/// Starts the notes of `chord`, semitones over A3 (57), held for `hold_ms`; the Sampler plays
/// its 220 Hz slot at those pitches.
fn play(engine: &mut SynthEngine, kind: &str, chord: &[i16], hold_ms: u32) {
    for (pad, semis) in chord.iter().enumerate() {
        match kind {
            "sampler" => engine.pad_hit(0, 0, pad as u8, semis * 100, 110, None),
            _ => engine.note_on(0, (57 + semis) as u8, 110, hold_ms),
        }
    }
}

fn release(engine: &mut SynthEngine, kind: &str, chord: &[i16]) {
    if kind == "sampler" {
        for pad in 0..chord.len() {
            engine.pad_release(0, 0, pad as u8);
        }
    }
}

fn render_ms(engine: &mut SynthEngine, ms: usize, into: &mut Vec<f32>) {
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..(RATE as usize * ms / 1000).div_ceil(BLOCK) {
        engine.render_interleaved_block(BLOCK, &mut left, &mut right, &mut out);
        into.extend_from_slice(&out);
    }
}

/// Plays `chords` one after another, each sounding `step_ms`; a Sampler hit is released at the
/// next chord.
fn sequence(engine: &mut SynthEngine, kind: &str, chords: &[&[i16]], step_ms: usize) -> Vec<f32> {
    let mut rendered = Vec::new();
    for chord in chords {
        play(engine, kind, chord, (step_ms * 9 / 10) as u32);
        render_ms(engine, step_ms, &mut rendered);
        release(engine, kind, chord);
    }
    render_ms(engine, 600, &mut rendered);
    rendered
}

fn write_wav(path: &str, interleaved: &[f32]) {
    let data: Vec<u8> = interleaved
        .iter()
        .flat_map(|sample| ((sample.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
        .collect();
    let mut file = std::fs::File::create(path).unwrap();
    file.write_all(b"RIFF").unwrap();
    file.write_all(&(36 + data.len() as u32).to_le_bytes())
        .unwrap();
    file.write_all(b"WAVEfmt ").unwrap();
    file.write_all(&16u32.to_le_bytes()).unwrap();
    file.write_all(&1u16.to_le_bytes()).unwrap();
    file.write_all(&2u16.to_le_bytes()).unwrap();
    file.write_all(&RATE.to_le_bytes()).unwrap();
    file.write_all(&(RATE * 4).to_le_bytes()).unwrap();
    file.write_all(&4u16.to_le_bytes()).unwrap();
    file.write_all(&16u16.to_le_bytes()).unwrap();
    file.write_all(b"data").unwrap();
    file.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
    file.write_all(&data).unwrap();
}

const MELODY: [&[i16]; 6] = [&[0], &[3], &[7], &[5], &[12], &[0]];
const CHORDS: [&[i16]; 3] = [&[0, 3, 7], &[5, 8, 12, 15], &[-2, 7]];

/// A held chord of `cents` over A3 with Vibrato on and `delay_ms` of fade-in, or off at `None`:
/// the Drum kit's long Low Tom and the Sampler's slot at those tunes.
fn vibrato_render(kind: &str, delay_ms: Option<f32>, cents: &[i16]) -> Vec<f32> {
    const SECONDS: usize = 3;
    let mut engine = engine_for(kind, false);
    if let Some(delay_ms) = delay_ms {
        engine.set_vibrato_param(0, VibratoParamId::Enabled, 1.0);
        engine.set_vibrato_param(0, VibratoParamId::DelayMs, delay_ms);
    }
    for (pad, cents) in cents.iter().enumerate() {
        match kind {
            "drum" => engine.pad_hit(0, 4, pad as u8, *cents, 110, None),
            "sampler" => engine.pad_hit(0, 0, pad as u8, *cents, 110, None),
            _ => engine.note_on(0, 57 + (*cents / 100) as u8, 110, (SECONDS * 1000) as u32),
        }
    }
    let mut rendered = Vec::new();
    render_ms(&mut engine, SECONDS * 1000, &mut rendered);
    rendered
}

fn vibrato_renders(dir: &str) {
    for kind in ["synth", "fm", "pluck", "drum", "sampler"] {
        for (name, vibrato) in [
            ("off", None),
            ("default", Some(0.0)),
            ("delay500", Some(500.0)),
        ] {
            write_wav(
                &format!("{dir}/{kind}-chord-{name}.wav"),
                &vibrato_render(kind, vibrato, &[0, 400, 700]),
            );
            write_wav(
                &format!("{dir}/measure/{kind}-single-{name}.wav"),
                &vibrato_render(kind, vibrato, &[0]),
            );
        }
    }
}

fn main() {
    let dir = std::env::args().nth(1).expect("output dir");
    std::fs::create_dir_all(format!("{dir}/measure")).unwrap();
    vibrato_renders(&dir);
    for kind in ["synth", "fm", "pluck", "sampler"] {
        for (name, glide) in [("plain", 0.0), ("glide150", 150.0)] {
            let mut engine = engine_for(kind, false);
            set(&mut engine, &[(GlideUnisonParamId::GlideTimeMs, glide)]);
            let melody = sequence(&mut engine, kind, &MELODY, 400);
            write_wav(&format!("{dir}/{kind}-melody-{name}.wav"), &melody);
            let mut engine = engine_for(kind, false);
            set(
                &mut engine,
                &[(GlideUnisonParamId::GlideTimeMs, glide * 2.0)],
            );
            let chords = sequence(&mut engine, kind, &CHORDS, 900);
            write_wav(&format!("{dir}/{kind}-chords-{name}.wav"), &chords);
        }
        if kind == "sampler" {
            continue;
        }
        for (voices, chord) in [(1.0, &[0, 4, 7][..]), (2.0, &[0, 4, 7]), (4.0, &[0, 7])] {
            let mut engine = engine_for(kind, false);
            set(
                &mut engine,
                &[
                    (GlideUnisonParamId::UnisonVoices, voices),
                    (GlideUnisonParamId::UnisonDetuneCents, 20.0),
                ],
            );
            let rendered = sequence(&mut engine, kind, &[chord], 2_500);
            write_wav(&format!("{dir}/{kind}-unison{voices}.wav"), &rendered);
            let mut engine = engine_for(kind, false);
            set(
                &mut engine,
                &[
                    (GlideUnisonParamId::UnisonVoices, voices),
                    (GlideUnisonParamId::UnisonDetuneCents, 20.0),
                ],
            );
            let rendered = sequence(&mut engine, kind, &[&[12]], 2_500);
            write_wav(
                &format!("{dir}/measure/{kind}-unison{voices}-a4.wav"),
                &rendered,
            );
        }
    }
    // One sine partial each: A3 then A4 gliding 200 ms, and A4 as 2 copies at 12 and 50 cents.
    let mut engine = engine_for("synth", true);
    set(&mut engine, &[(GlideUnisonParamId::GlideTimeMs, 200.0)]);
    let mut rendered = Vec::new();
    play(&mut engine, "synth", &[0], 300);
    render_ms(&mut engine, 500, &mut rendered);
    play(&mut engine, "synth", &[12], 1_000);
    render_ms(&mut engine, 1_000, &mut rendered);
    write_wav(&format!("{dir}/measure/glide-a3-a4-200ms.wav"), &rendered);
    for detune in [12.0, 50.0] {
        let mut engine = engine_for("synth", true);
        set(
            &mut engine,
            &[
                (GlideUnisonParamId::UnisonVoices, 2.0),
                (GlideUnisonParamId::UnisonDetuneCents, detune),
            ],
        );
        let mut rendered = Vec::new();
        play(&mut engine, "synth", &[12], 8_000);
        render_ms(&mut engine, 8_000, &mut rendered);
        write_wav(
            &format!("{dir}/measure/unison2-a4-{detune}c.wav"),
            &rendered,
        );
    }
}
