use super::super::fx::FxBusState;
use super::super::fx_param::FxParamId;
use super::*;
use crate::synth::{
    default_synth_config, FxBusConfig, FxBusSlotConfig, InstrumentMixerConfig,
    InstrumentSlotConfig, InstrumentsConfig, MixerConfig, MixerRoute, TempoAnchor,
    DEFAULT_PAN_POSITIONS,
};
use serde_json::{json, Value};

const SAMPLE_RATE: u32 = 48_000;

fn config(delay: &[(&str, Value)]) -> InstrumentsConfig {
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
                    kind: "delay".into(),
                    params: delay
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

fn render(engine: &mut SynthEngine, frames: usize) -> Vec<f32> {
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    engine.render_interleaved_block(frames, &mut left, &mut right, &mut out);
    out
}

/// A held note and its echoes, in 256-frame blocks.
fn played(delay: &[(&str, Value)]) -> Vec<u32> {
    let mut engine = SynthEngine::new(SAMPLE_RATE);
    engine.set_instruments(config(delay));
    engine.note_on(0, 60, 100, 4_000);
    (0..200)
        .flat_map(|_| render(&mut engine, 256))
        .map(f32::to_bits)
        .collect()
}

fn read_head(engine: &SynthEngine) -> f32 {
    match &engine.bus_mix.chains[0].slot_state[0] {
        FxBusState::Delay { cache, .. } => cache.current_samples(),
        _ => panic!("delay state"),
    }
}

#[test]
fn a_delay_with_its_mode_and_note_at_their_defaults_plays_as_one_without_them() {
    let fixed = [("timeMs", json!(300)), ("feedback", json!(0.5))];
    let with_defaults = [
        ("timeMs", json!(300)),
        ("feedback", json!(0.5)),
        ("timeMode", json!(0)),
        ("timePulses", json!(12)),
    ];
    assert_eq!(played(&fixed), played(&with_defaults));
}

#[test]
fn a_quarter_note_delay_at_120_bpm_plays_as_its_500_ms_twin() {
    let fixed = [("timeMs", json!(500)), ("feedback", json!(0.5))];
    let note = [
        ("timeMs", json!(250)),
        ("feedback", json!(0.5)),
        ("timeMode", json!(1)),
        ("timePulses", json!(24)),
    ];
    assert_eq!(played(&fixed), played(&note));
}

#[test]
fn a_note_delay_glides_to_a_new_tempo_and_holds_between_retimes() {
    let mut engine = SynthEngine::new(SAMPLE_RATE);
    engine.set_instruments(config(&[("timeMode", json!(1)), ("timePulses", json!(24))]));
    engine.note_on(0, 60, 100, 60_000);
    render(&mut engine, 256);
    assert_eq!(read_head(&engine), 24_000.0, "1/4 at 120 BPM");

    engine.tempo_anchor(TempoAnchor::Tempo { bpm: 90.0 });
    render(&mut engine, 256);
    let gliding = read_head(&engine);
    assert!(gliding > 24_000.0 && gliding < 32_000.0, "{gliding}");
    for _ in 0..200 {
        render(&mut engine, 256);
    }
    assert!(
        (read_head(&engine) - 32_000.0).abs() < 0.01,
        "1/4 at 90 BPM"
    );

    engine.set_fx_bus_param(0, 0, FxParamId::TimeMs, 100.0);
    render(&mut engine, 256);
    assert!(
        (read_head(&engine) - 32_000.0).abs() < 0.01,
        "a fixed Time waits for ms mode"
    );
    engine.set_fx_bus_param(0, 0, FxParamId::TimePulses, 12.0);
    for _ in 0..200 {
        render(&mut engine, 256);
    }
    assert!(
        (read_head(&engine) - 16_000.0).abs() < 0.01,
        "1/8 at 90 BPM"
    );
    engine.set_fx_bus_param(0, 0, FxParamId::TimeMode, 0.0);
    for _ in 0..200 {
        render(&mut engine, 256);
    }
    assert!(
        (read_head(&engine) - 4_800.0).abs() < 0.01,
        "back on 100 ms"
    );
}

#[test]
fn a_load_lands_a_note_delay_on_the_clock_time_not_its_saved_ms() {
    let mut engine = SynthEngine::new(SAMPLE_RATE);
    engine.tempo_anchor(TempoAnchor::Tempo { bpm: 90.0 });
    engine.set_instruments(config(&[("timeMs", json!(100))]));
    render(&mut engine, 256);
    assert_eq!(read_head(&engine), 4_800.0);
    engine.set_instruments(config(&[
        ("timeMs", json!(100)),
        ("timeMode", json!(1)),
        ("timePulses", json!(24)),
    ]));
    assert!(
        (read_head(&engine) - 32_000.0).abs() < 0.01,
        "1/4 at 90 BPM"
    );
}

#[test]
fn a_note_delay_clamps_to_the_longest_time() {
    let mut engine = SynthEngine::new(SAMPLE_RATE);
    engine.tempo_anchor(TempoAnchor::Tempo { bpm: 20.0 });
    engine.set_instruments(config(&[("timeMode", json!(1)), ("timePulses", json!(96))]));
    render(&mut engine, 256);
    assert_eq!(read_head(&engine), 288_000.0, "6 s, not a 12 s whole note");
}

/// A patch load at a new tempo sends the tempo anchor first and the config right after, both on
/// the source's next block, which the routing-tree executor runs a block ahead of the engine's
/// own clock; the loaded note delay lands on the new tempo's time, with no glide from the old.
#[cfg(feature = "routing-tree-executor")]
#[test]
fn a_load_at_a_new_tempo_a_block_ahead_lands_on_the_new_tempo() {
    let mut engine = SynthEngine::new(SAMPLE_RATE);
    engine.set_instruments(config(&[("timeMode", json!(1)), ("timePulses", json!(24))]));
    render(&mut engine, 256);
    assert_eq!(read_head(&engine), 24_000.0, "1/4 at 120 BPM");
    let next_block = engine.sample_clock() + 256;
    engine.with_routing_tree_source_event_sample_clock(next_block, |engine| {
        engine.tempo_anchor(TempoAnchor::Tempo { bpm: 90.0 });
        engine.set_instruments(config(&[
            ("timeMs", json!(100)),
            ("timeMode", json!(1)),
            ("timePulses", json!(24)),
        ]));
    });
    assert!(
        (read_head(&engine) - 32_000.0).abs() < 0.01,
        "1/4 at 90 BPM: {}",
        read_head(&engine)
    );
}
