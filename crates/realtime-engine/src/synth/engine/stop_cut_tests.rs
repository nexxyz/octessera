use super::*;
use crate::synth::steal_declick::STEAL_FADE_FRAMES;
use serde_json::json;

const RATE: u32 = 44_100;
const BLOCK: usize = STEAL_FADE_FRAMES as usize;
const KINDS: [&str; 5] = ["synth", "fm", "pluck", "drum", "sampler"];

fn slot(kind: &str, route: MixerRoute) -> InstrumentSlotConfig {
    let mut synth = default_synth_config();
    synth.amp_env.attack_ms = 0.0;
    synth.amp_env.sustain_pct = 100.0;
    synth.amp_env.release_ms = 10_000.0;
    InstrumentSlotConfig {
        fm: None,
        pluck: None,
        drum: None,
        kind: kind.into(),
        synth,
        mixer: Some(InstrumentMixerConfig {
            route,
            pan_pos: DEFAULT_PAN_POSITIONS / 2,
            volume: 100.0,
        }),
    }
}

fn fx(kind: &str, params: &[(&str, f32)]) -> FxBusSlotConfig {
    FxBusSlotConfig::Config {
        kind: kind.into(),
        params: params
            .iter()
            .map(|(key, value)| ((*key).to_string(), json!(value)))
            .collect(),
    }
}

/// Slot 0 plays `kind`, through bus 1 when `route` says so, with a sample on every sampler key.
fn engine(kind: &str, route: MixerRoute, mixer: Option<MixerConfig>) -> SynthEngine {
    let mut engine = SynthEngine::new(RATE);
    engine.set_instruments(InstrumentsConfig {
        instruments: vec![slot(kind, route)],
        mixer,
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
    let mut bank = SampleBankConfig::default();
    for sample in &mut bank.slots {
        sample.buffer = Some(SampleBuffer {
            samples: vec![0.8; RATE as usize * 4].into(),
            channels: 1,
            sample_rate: RATE,
        });
    }
    engine.set_sample_banks(vec![bank; INSTRUMENT_SLOT_COUNT]);
    engine
}

fn play(engine: &mut SynthEngine, kind: &str) {
    if kind == "drum" {
        engine.tile_hit(0, 3, 0, 0, 127);
    } else {
        engine.note_on(0, 48, 127, 60_000);
    }
}

fn render_block(engine: &mut SynthEngine) -> Vec<f32> {
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    engine.render_interleaved_block(BLOCK, &mut left, &mut right, &mut out);
    out
}

/// The largest step between neighboring frames of one channel, from `before` on.
fn max_step(before: f32, frames: &[f32]) -> f32 {
    let mut previous = before;
    frames.iter().step_by(2).fold(0.0_f32, |max, sample| {
        let step = (sample - previous).abs();
        previous = *sample;
        max.max(step)
    })
}

fn peak(frames: &[f32]) -> f32 {
    frames
        .iter()
        .fold(0.0_f32, |peak, sample| peak.max(sample.abs()))
}

fn sounding_voices(engine: &SynthEngine) -> usize {
    let snapshot = engine.profile_snapshot();
    snapshot.active_synth_voices + snapshot.active_sample_voices
}

#[test]
fn stop_fades_every_instrument_out_within_one_quantum_without_a_click() {
    for kind in KINDS {
        let mut engine = engine(kind, MixerRoute::Direct, None);
        play(&mut engine, kind);
        render_block(&mut engine);
        let before = render_block(&mut engine);
        let level = peak(&before);
        assert!(level > 0.01, "{kind}: plays at {level}");
        let own_step = max_step(before[0], &before[2..]);

        let _ = engine.all_notes_off();
        let cut = render_block(&mut engine);
        let step = max_step(before[before.len() - 2], &cut);
        assert!(
            step <= own_step + 2.0 * level / STEAL_FADE_FRAMES as f32 + 1.0e-6,
            "{kind}: the cut steps {step}, the sound itself {own_step}, level {level}"
        );
        assert_eq!(
            cut[cut.len() - 2..],
            [0.0, 0.0],
            "{kind}: silent at the end"
        );
        assert_eq!(sounding_voices(&engine), 0, "{kind}: every voice ended");
        assert!(render_block(&mut engine)
            .iter()
            .all(|sample| *sample == 0.0));
    }
}

/// A synth through a feedback delay on bus 1, a reverb on the master and a Global Dub Throw.
fn tails_engine() -> SynthEngine {
    let mixer = MixerConfig {
        buses: vec![FxBusConfig {
            slots: vec![fx(
                "delay",
                &[
                    ("feedbackPct", 90.0),
                    ("mixPct", 100.0),
                    ("timePulses", 3.0),
                ],
            )],
            ..FxBusConfig::default()
        }],
        master: Some(MasterFxConfig {
            slots: vec![fx("reverb", &[("mixPct", 100.0)])],
        }),
    };
    let mut engine = engine("synth", MixerRoute::FxBus(0), Some(mixer));
    let params = BTreeMap::from([
        ("timePulses".into(), json!(12.0)),
        ("feedbackPct".into(), json!(80.0)),
        ("mixPct".into(), json!(100.0)),
    ]);
    let start = prepare_momentary_fx_start_with_epoch(
        "throw".into(),
        1,
        "dub_throw".into(),
        params,
        MomentaryFxTarget::Global,
        RATE,
    )
    .unwrap();
    drop(engine.apply_prepared_momentary_fx_start(start));
    engine.note_on(0, 60, 127, 30);
    engine
}

#[test]
fn stop_clears_the_bus_master_and_play_fx_tails() {
    let mut engine = tails_engine();
    let mut tail = 0.0_f32;
    for _ in 0..(RATE as usize / BLOCK) {
        tail = peak(&render_block(&mut engine));
    }
    assert!(tail > 1.0e-3, "the tails ring on at {tail}");
    assert!(!engine.momentary_fx.is_empty());

    let _ = engine.all_notes_off();
    render_block(&mut engine);
    for block in 0..(RATE as usize / BLOCK) {
        let out = render_block(&mut engine);
        assert!(
            out.iter().all(|sample| *sample == 0.0),
            "block {block} after the cut: {}",
            peak(&out)
        );
    }
    assert!(engine.momentary_fx.is_empty());
    assert!(engine.is_idle());
}

#[test]
fn a_note_right_after_stop_plays_on_after_the_dip() {
    let mut engine = engine("synth", MixerRoute::Direct, None);
    play(&mut engine, "synth");
    render_block(&mut engine);
    let _ = engine.all_notes_off();
    play(&mut engine, "synth");
    render_block(&mut engine);
    render_block(&mut engine);
    assert_eq!(engine.profile_snapshot().active_synth_voices, 1);
    assert!(peak(&render_block(&mut engine)) > 0.01);
}

/// The worker pipeline renders one block ahead: the controls handed to the call that returns
/// block `cut - 1` land on block `cut`'s start, where the inline engine applies them.
#[cfg(feature = "routing-tree-executor")]
#[test]
fn routing_tree_stop_matches_the_inline_cut_bit_for_bit() {
    let mut worker = tails_engine();
    let mut inline = tails_engine();
    let (lifecycle, mut runtime) =
        SourceWorkerLifecycle::start_routing_tree_prewarmed(&mut worker, BLOCK).unwrap();
    runtime.set_deadline_for_test(std::time::Duration::from_secs(1));
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    let cut = 200;
    let mut tail = 0.0_f32;
    for block in 0..400 {
        if block == cut {
            let _ = inline.all_notes_off();
        }
        let disposition = if block + 1 == cut {
            worker.render_interleaved_block_with_source_runtime_ready_with_controls(
                &mut runtime,
                BLOCK,
                &mut left,
                &mut right,
                &mut out,
                |engine| {
                    drop(engine.all_notes_off());
                    Ok(())
                },
            )
        } else {
            worker.render_interleaved_block_with_source_runtime(
                &mut runtime,
                BLOCK,
                &mut left,
                &mut right,
                &mut out,
            )
        };
        assert_eq!(disposition, SourceWorkerRenderDisposition::Fresh);
        let expected = render_block(&mut inline);
        for (a, b) in out.iter().zip(&expected) {
            assert_eq!(a.to_bits(), b.to_bits(), "block {block}: {a} vs {b}");
        }
        if block + 1 == cut {
            tail = peak(&expected);
        }
        if block > cut {
            assert!(out.iter().all(|sample| *sample == 0.0), "block {block}");
        }
    }
    assert!(tail > 1.0e-3, "the tails rang at {tail} before the cut");
    let retirement = runtime.retire();
    assert_eq!(lifecycle.shutdown(retirement).joined_workers, 2);
}
