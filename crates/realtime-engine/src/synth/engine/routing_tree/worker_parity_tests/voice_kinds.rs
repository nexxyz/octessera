use super::*;
use crate::synth::{DrumParamId, FmParamId, PluckParamId, SynthParamId};

const KINDS: [&str; 5] = ["synth", "fm", "pluck", "drum", "sampler"];

fn one_shot_banks() -> Vec<SampleBankConfig> {
    let samples: Vec<f32> = (0..30_000)
        .map(|frame| (frame as f32 * 0.05).sin() * (1.0 - frame as f32 / 30_000.0) * 0.5)
        .collect();
    let mut banks = vec![SampleBankConfig::default(); INSTRUMENT_SLOT_COUNT];
    banks[0].slots[0].buffer = Some(SampleBuffer {
        samples: samples.into(),
        channels: 1,
        sample_rate: SAMPLE_BUFFER_RATE,
    });
    banks
}

fn start_voices(engine: &mut SynthEngine, kind: &str) {
    match kind {
        "drum" => {
            for voice in [0, 3, 6] {
                engine.pad_hit(0, voice, voice, 0, 110, None);
            }
        }
        "sampler" => {
            drop(engine.set_sample_banks(one_shot_banks()));
            for (pad, pitch_cents, length_ms) in
                [(0, 0, None), (1, 700, Some(30)), (2, 1_200, None)]
            {
                engine.pad_hit(0, 0, pad, pitch_cents, 110, length_ms);
            }
        }
        _ => {
            for (note, velocity) in [(60, 100), (67, 90), (72, 80)] {
                engine.note_on(0, note, velocity, 300);
            }
        }
    }
    let voices = engine.profile_snapshot();
    assert_eq!(
        voices.active_synth_voices + voices.active_sample_voices,
        3,
        "{kind} voices"
    );
}

fn glide_voice_param(engine: &mut SynthEngine, kind: &str) -> ScalarMutation {
    match kind {
        "synth" => engine.set_synth_param_typed(0, SynthParamId::AmpGainPct, 30.0),
        "fm" => engine.set_fm_param_typed(0, FmParamId::Index, 80.0),
        "pluck" => engine.set_pluck_param_typed(0, PluckParamId::BrightnessPct, 20.0),
        "drum" => engine.set_drum_param_typed(0, 0, DrumParamId::TonePct, 20.0),
        _ => engine.set_sample_bank_param_typed(0, SampleBankParamId::FilterCutoffHz, 700.0),
    }
}

#[test]
fn a_slot_sounding_synth_and_sample_voices_renders_the_same_on_the_routing_tree_workers() {
    for rate in RATES {
        for route in ["direct", "fx_bus_1"] {
            let label = format!("synth and sample voices via {route} at {rate} Hz");
            let mut routed = SynthEngine::new(rate);
            let mut inline = SynthEngine::new(rate);
            for engine in [&mut routed, &mut inline] {
                engine.set_instruments(one_instrument_config("synth", route));
                drop(engine.set_sample_banks(one_shot_banks()));
                // Sample voices join the synth's in one slot, as a type-change tail would.
                engine.slot_kind[0] = InstrumentKind::Sample;
                for (pad, pitch_cents) in [(0, 0), (1, 700)] {
                    engine.pad_hit(0, 0, pad, pitch_cents, 110, None);
                }
                engine.slot_kind[0] = InstrumentKind::Synth;
                for (note, velocity) in [(60, 100), (67, 90), (72, 80)] {
                    engine.note_on(0, note, velocity, 300);
                }
                let voices = engine.profile_snapshot();
                assert_eq!(
                    (voices.active_synth_voices, voices.active_sample_voices),
                    (3, 2),
                    "{label} voices"
                );
            }
            assert_worker_render_matches_inline(&mut routed, &mut inline, &label, |_, _, _| {});
        }
    }
}

#[test]
fn every_voice_kind_renders_the_same_on_the_routing_tree_workers() {
    for rate in RATES {
        for kind in KINDS {
            for route in ["direct", "fx_bus_1"] {
                let label = format!("{kind} via {route} at {rate} Hz");
                let mut routed = SynthEngine::new(rate);
                let mut inline = SynthEngine::new(rate);
                for engine in [&mut routed, &mut inline] {
                    engine.set_instruments(one_instrument_config(kind, route));
                    start_voices(engine, kind);
                }
                assert_worker_render_matches_inline(
                    &mut routed,
                    &mut inline,
                    &label,
                    |engine, block, routed| {
                        if block + usize::from(routed) == 20 {
                            assert_eq!(
                                glide_voice_param(engine, kind),
                                ScalarMutation::Changed,
                                "{label} glide"
                            );
                        }
                    },
                );
            }
        }
    }
}

#[test]
fn every_voice_kind_with_vibrato_renders_the_same_on_the_routing_tree_workers() {
    use crate::synth::VibratoParamId;
    for kind in KINDS {
        let label = format!("{kind} with vibrato");
        let mut routed = SynthEngine::new(48_000);
        let mut inline = SynthEngine::new(48_000);
        for engine in [&mut routed, &mut inline] {
            engine.set_instruments(one_instrument_config(kind, "direct"));
            engine.set_vibrato_param(0, VibratoParamId::Enabled, 1.0);
            engine.set_vibrato_param(0, VibratoParamId::DelayMs, 50.0);
            start_voices(engine, kind);
        }
        assert_worker_render_matches_inline(
            &mut routed,
            &mut inline,
            &label,
            |engine, block, routed| {
                if block + usize::from(routed) == 20 {
                    assert_eq!(
                        engine.set_vibrato_param(0, VibratoParamId::DepthCents, 60.0),
                        ScalarMutation::Changed,
                        "{label} depth"
                    );
                }
            },
        );
    }
}

#[test]
fn every_voice_kind_with_a_locked_note_vibrato_renders_the_same_on_the_routing_tree_workers() {
    use crate::synth::{TempoAnchor, VibratoParamId};
    for kind in KINDS {
        let label = format!("{kind} with a locked note vibrato");
        let mut routed = SynthEngine::new(48_000);
        let mut inline = SynthEngine::new(48_000);
        for engine in [&mut routed, &mut inline] {
            engine.set_instruments(one_instrument_config(kind, "direct"));
            engine.set_vibrato_param(0, VibratoParamId::Enabled, 1.0);
            engine.set_vibrato_param(0, VibratoParamId::DepthCents, 60.0);
            engine.set_vibrato_param(0, VibratoParamId::RateMode, 1.0);
            engine.set_vibrato_param(0, VibratoParamId::RatePulses, 12.0);
            engine.tempo_anchor(TempoAnchor::Snap {
                bpm: 100.0,
                pulse: 0.0,
            });
            start_voices(engine, kind);
        }
        assert_worker_render_matches_inline(
            &mut routed,
            &mut inline,
            &label,
            |engine, block, routed| {
                if block + usize::from(routed) == 20 {
                    engine.with_event_frame_offset(40, |engine| {
                        engine.tempo_anchor(TempoAnchor::Tempo { bpm: 137.0 });
                    });
                }
            },
        );
    }
}

#[test]
fn glides_and_unison_copies_render_the_same_on_the_routing_tree_workers() {
    use crate::synth::GlideUnisonParamId;
    for kind in ["synth", "fm", "pluck", "sampler"] {
        let label = format!("{kind} with glide and unison");
        let mut routed = SynthEngine::new(48_000);
        let mut inline = SynthEngine::new(48_000);
        for engine in [&mut routed, &mut inline] {
            engine.set_instruments(one_instrument_config(kind, "direct"));
            engine.set_glide_unison_param(0, GlideUnisonParamId::GlideTimeMs, 120.0);
            engine.set_glide_unison_param(0, GlideUnisonParamId::UnisonVoices, 2.0);
            engine.set_glide_unison_param(0, GlideUnisonParamId::UnisonDetuneCents, 20.0);
            if kind == "sampler" {
                drop(engine.set_sample_banks(one_shot_banks()));
                engine.pad_hit(0, 0, 0, 0, 110, None);
                engine
                    .with_event_frame_offset(32, |engine| engine.pad_hit(0, 0, 1, 700, 110, None));
            } else {
                engine.note_on(0, 60, 100, 300);
                engine.with_event_frame_offset(32, |engine| {
                    engine.note_on(0, 64, 100, 300);
                    engine.note_on(0, 67, 100, 300);
                });
            }
        }
        assert_worker_render_matches_inline(&mut routed, &mut inline, &label, |_, _, _| {});
    }
}
