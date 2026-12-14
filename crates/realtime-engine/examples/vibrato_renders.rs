use realtime_engine::synth::{
    default_synth_config, DrumConfig, DrumParamId, FmConfig, InstrumentsConfig, PluckConfig,
    SampleBankConfig, SampleBuffer, SynthEngine, VibratoParamId,
};
use std::io::Write;

const RATE: u32 = 48_000;
const SECONDS: usize = 3;

fn engine_for(kind: &str) -> SynthEngine {
    let mut engine = SynthEngine::new(RATE);
    let slot = serde_json::from_value(serde_json::json!({
        "type": kind,
        "synth": serde_json::to_value(default_synth_config()).unwrap(),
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

fn play(engine: &mut SynthEngine, kind: &str, cents: &[i16]) {
    for (tile, cents) in cents.iter().enumerate() {
        match kind {
            "drum" => engine.tile_hit(0, 4, tile as u8, *cents, 110),
            "sampler" => engine.tile_hit(0, 0, tile as u8, *cents, 110),
            _ => engine.note_on(0, 57 + (*cents / 100) as u8, 110, (SECONDS * 1000) as u32),
        }
    }
}

fn render(kind: &str, vibrato: Option<f32>, cents: &[i16]) -> Vec<f32> {
    let mut engine = engine_for(kind);
    if let Some(delay_ms) = vibrato {
        engine.set_vibrato_param(0, VibratoParamId::Enabled, 1.0);
        engine.set_vibrato_param(0, VibratoParamId::DelayMs, delay_ms);
    }
    play(&mut engine, kind, cents);
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    let mut rendered = Vec::new();
    for _ in 0..(RATE as usize * SECONDS / 128) {
        engine.render_interleaved_block(128, &mut left, &mut right, &mut out);
        rendered.extend_from_slice(&out);
    }
    rendered
}

fn write_wav(path: &str, interleaved: &[f32]) {
    let data: Vec<u8> = interleaved
        .iter()
        .flat_map(|sample| ((sample.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes())
        .collect();
    let mut file = std::fs::File::create(path).unwrap();
    let byte_rate = RATE * 4;
    file.write_all(b"RIFF").unwrap();
    file.write_all(&(36 + data.len() as u32).to_le_bytes())
        .unwrap();
    file.write_all(b"WAVEfmt ").unwrap();
    file.write_all(&16u32.to_le_bytes()).unwrap();
    file.write_all(&1u16.to_le_bytes()).unwrap();
    file.write_all(&2u16.to_le_bytes()).unwrap();
    file.write_all(&RATE.to_le_bytes()).unwrap();
    file.write_all(&byte_rate.to_le_bytes()).unwrap();
    file.write_all(&4u16.to_le_bytes()).unwrap();
    file.write_all(&16u16.to_le_bytes()).unwrap();
    file.write_all(b"data").unwrap();
    file.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
    file.write_all(&data).unwrap();
}

fn main() {
    let dir = std::env::args().nth(1).expect("output dir");
    std::fs::create_dir_all(format!("{dir}/measure")).unwrap();
    for kind in ["synth", "fm", "pluck", "drum", "sampler"] {
        let chord: &[i16] = &[0, 400, 700];
        for (name, vibrato) in [
            ("off", None),
            ("default", Some(0.0)),
            ("delay500", Some(500.0)),
        ] {
            write_wav(
                &format!("{dir}/{kind}-chord-{name}.wav"),
                &render(kind, vibrato, chord),
            );
            write_wav(
                &format!("{dir}/measure/{kind}-single-{name}.wav"),
                &render(kind, vibrato, &[0]),
            );
        }
    }
}
