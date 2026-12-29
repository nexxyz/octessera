use super::*;
use crate::instrument_presets::instrument_presets;
use crate::native_menu::{FactoryLoadKind, NativeMenuAction, PlatformAction};
use realtime_engine::synth::{InstrumentSlotConfig, SynthEngine};

const SAMPLE_RATE: u32 = 48_000;
const NOTES: [u8; 5] = [36, 48, 60, 72, 84];
const NOTE_MS: u32 = 300;
const STEP_FRAMES: usize = 24_000;
const TAIL_FRAMES: usize = SAMPLE_RATE as usize * 3;

fn factory_slot(kind: FactoryLoadKind, id: &str) -> InstrumentSlotConfig {
    let action = format!("{kind:?} {id}");
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .execute_confirmed_action(NativeMenuAction::PlatformEffect(
            PlatformAction::FactoryInstrumentLoad {
                kind,
                slot: 0,
                id: id.into(),
            },
        ))
        .unwrap();
    serde_json::from_value(runner.instrument_audio_config(0).unwrap())
        .unwrap_or_else(|error| panic!("{action}: {error}"))
}

fn render(slot: InstrumentSlotConfig, drum: bool) -> (Vec<f32>, Vec<usize>) {
    let mut engine = SynthEngine::new(SAMPLE_RATE);
    engine.apply_prepared_instrument_owner(
        0,
        realtime_engine::synth::prepare_instrument_slot_config(slot),
        None,
    );
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    let mut mono = Vec::new();
    let mut onsets = Vec::new();
    let hits: Vec<u8> = if drum {
        (0..8).collect()
    } else {
        NOTES.to_vec()
    };
    for (step, hit) in hits.into_iter().enumerate() {
        onsets.push(mono.len());
        if drum {
            engine.pad_hit(0, hit, hit, 0, 110, None);
        } else {
            engine.note_on(0, hit, 110, NOTE_MS);
        }
        while mono.len() < (step + 1) * STEP_FRAMES {
            engine.render_interleaved_block(128, &mut left, &mut right, &mut out);
            mono.extend(
                out.chunks(2)
                    .map(|frame| frame[0].abs().max(frame[1].abs())),
            );
        }
    }
    let end = mono.len() + TAIL_FRAMES;
    while mono.len() < end {
        engine.render_interleaved_block(128, &mut left, &mut right, &mut out);
        mono.extend(
            out.chunks(2)
                .map(|frame| frame[0].abs().max(frame[1].abs())),
        );
    }
    (mono, onsets)
}

fn assert_sane(kind: FactoryLoadKind, id: &str) {
    let action = format!("{kind:?} {id}");
    let (peaks, onsets) = render(factory_slot(kind, id), kind == FactoryLoadKind::DrumKit);
    assert!(
        peaks.iter().all(|value| value.is_finite()),
        "{action}: non-finite output"
    );
    let loudest = peaks.iter().copied().fold(0.0_f32, f32::max);
    assert!(loudest < 1.0, "{action}: clips at {loudest}");
    for onset in onsets {
        let early = peaks[onset..onset + SAMPLE_RATE as usize / 20]
            .iter()
            .copied()
            .fold(0.0_f32, f32::max);
        assert!(early > 1.0e-3, "{action}: silent note at frame {onset}");
    }
    let tail = &peaks[peaks.len() - SAMPLE_RATE as usize / 10..];
    assert!(
        tail.iter().all(|value| *value < 1.0e-4),
        "{action}: still sounding three seconds after the last note"
    );
}

#[test]
fn every_factory_sound_plays_stays_below_clipping_and_ends() {
    for (family, kind) in [
        ("synth", FactoryLoadKind::SynthPreset),
        ("fm", FactoryLoadKind::FmPreset),
        ("pluck", FactoryLoadKind::PluckPreset),
        ("drum", FactoryLoadKind::DrumKit),
    ] {
        for preset in instrument_presets(family) {
            assert_sane(kind, &preset.id);
        }
    }
}
