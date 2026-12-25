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
        vibrato: Default::default(),
        voicing: Default::default(),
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

        engine.all_notes_off();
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

fn start_play_fx(engine: &mut SynthEngine, epoch: u64, kind: &str, params: &[(&str, f32)]) {
    let params = params
        .iter()
        .map(|(key, value)| ((*key).to_string(), json!(value)))
        .collect();
    let start = prepare_momentary_fx_start_with_epoch(
        format!("fx{epoch}"),
        epoch,
        kind.into(),
        params,
        MomentaryFxTarget::Global,
        RATE,
    )
    .unwrap();
    drop(engine.apply_prepared_momentary_fx_start(start));
}

const THROW: [(&str, f32); 3] = [
    ("timePulses", 12.0),
    ("feedbackPct", 80.0),
    ("mixPct", 100.0),
];

/// A synth through a feedback delay on bus 1 and a reverb on the master, a held Global Dub Throw
/// and a Wash already let go of, still ringing out its tail.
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
    start_play_fx(&mut engine, 1, "dub_throw", &THROW);
    start_play_fx(&mut engine, 2, "wash", &[("releaseMs", 8_000.0)]);
    engine.note_on(0, 60, 127, 30);
    for _ in 0..(RATE as usize / BLOCK / 2) {
        render_block(&mut engine);
    }
    drop(engine.momentary_fx_stop_by_epoch(2));
    engine
}

fn play_fx_epochs(engine: &SynthEngine) -> Vec<u64> {
    engine
        .momentary_fx
        .iter()
        .map(|state| state.epoch)
        .collect()
}

#[test]
fn stop_clears_the_bus_master_and_play_fx_tails_and_keeps_a_held_play_fx() {
    let mut engine = tails_engine();
    let mut tail = 0.0_f32;
    for _ in 0..(RATE as usize / BLOCK / 2) {
        tail = peak(&render_block(&mut engine));
    }
    assert!(tail > 1.0e-3, "the tails ring on at {tail}");
    assert_eq!(play_fx_epochs(&engine), [1, 2]);

    engine.all_notes_off();
    render_block(&mut engine);
    for block in 0..(RATE as usize / BLOCK) {
        let out = render_block(&mut engine);
        assert!(
            out.iter().all(|sample| *sample == 0.0),
            "block {block} after the cut: {}",
            peak(&out)
        );
    }
    assert_eq!(play_fx_epochs(&engine), [1], "the held Dub Throw stays");
}

/// After Stop the held Dub Throw echoes a new note, and once let go a new press of its type
/// takes over its tail.
#[test]
fn a_held_play_fx_still_works_after_stop_and_can_be_taken_over() {
    let mut engine = tails_engine();
    engine.all_notes_off();
    render_block(&mut engine);
    for epoch in [1, 3] {
        if epoch == 3 {
            drop(engine.momentary_fx_stop_by_epoch(1));
            start_play_fx(&mut engine, 3, "dub_throw", &THROW);
            assert_eq!(play_fx_epochs(&engine), [3]);
        }
        engine.note_on(0, 60, 127, 30);
        let mut echo = 0.0_f32;
        for block in 0..(RATE as usize / BLOCK) {
            let out = render_block(&mut engine);
            if block > RATE as usize / BLOCK / 2 {
                echo = echo.max(peak(&out));
            }
        }
        assert!(echo > 1.0e-3, "epoch {epoch} echoes at {echo}");
    }
}

/// A note struck with the cut starts once it is over, with the same attack as on a fresh engine.
#[test]
fn a_note_right_after_stop_keeps_its_whole_attack() {
    let mut engine = engine("synth", MixerRoute::Direct, None);
    play(&mut engine, "synth");
    render_block(&mut engine);
    engine.all_notes_off();
    play(&mut engine, "synth");
    assert!(render_block(&mut engine)
        .iter()
        .all(|sample| sample.abs() < 1.0));
    let after = render_block(&mut engine);

    let mut fresh = engine_for_attack();
    let expected = render_block(&mut fresh);
    assert!(peak(&expected) > 0.01);
    for (frame, (a, b)) in after.iter().zip(&expected).enumerate() {
        assert_eq!(a.to_bits(), b.to_bits(), "frame {frame}: {a} vs {b}");
    }
}

fn engine_for_attack() -> SynthEngine {
    let mut fresh = engine("synth", MixerRoute::Direct, None);
    play(&mut fresh, "synth");
    fresh
}

#[test]
fn stop_fades_a_sample_preview_out_without_a_click() {
    let mut engine = engine("synth", MixerRoute::Direct, None);
    drop(engine.preview_sample(SampleBuffer {
        samples: vec![0.5; RATE as usize].into(),
        channels: 1,
        sample_rate: RATE,
    }));
    let before = render_block(&mut engine);
    engine.all_notes_off();
    let cut = render_block(&mut engine);
    let step = max_step(before[before.len() - 2], &cut);
    assert!(step <= 0.5 * 2.0 / STEAL_FADE_FRAMES as f32, "step {step}");
    assert!(render_block(&mut engine)
        .iter()
        .all(|sample| *sample == 0.0));
    assert_eq!(engine.profile_snapshot().active_preview_sample_voices, 0);
}

/// The worker pipeline renders one block ahead: the controls handed to the call that returns
/// block `cut - 1` land on block `cut`'s start, where the inline engine applies them.
#[cfg(feature = "routing-tree-executor")]
fn assert_routing_tree_cut_matches_inline(note_with_cut: bool) {
    let mut worker = tails_engine();
    let mut inline = tails_engine();
    let (lifecycle, mut runtime) =
        SourceWorkerLifecycle::start_routing_tree_prewarmed(&mut worker, BLOCK).unwrap();
    runtime.set_deadline_for_test(std::time::Duration::from_secs(1));
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    let cut = 100;
    let stop = |engine: &mut SynthEngine| {
        engine.all_notes_off();
        if note_with_cut {
            engine.note_on(0, 60, 127, 30);
        }
    };
    let mut tail = 0.0_f32;
    for block in 0..300 {
        if block == cut {
            stop(&mut inline);
        }
        let disposition = if block + 1 == cut {
            worker.render_interleaved_block_with_source_runtime_ready_with_controls(
                &mut runtime,
                BLOCK,
                &mut left,
                &mut right,
                &mut out,
                |engine| {
                    stop(engine);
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
        if block > cut && !note_with_cut {
            assert!(out.iter().all(|sample| *sample == 0.0), "block {block}");
        }
    }
    assert!(tail > 1.0e-3, "the tails rang at {tail} before the cut");
    let retirement = runtime.retire();
    assert_eq!(lifecycle.shutdown(retirement).joined_workers, 2);
}

#[cfg(feature = "routing-tree-executor")]
#[test]
fn routing_tree_stop_matches_the_inline_cut_bit_for_bit() {
    assert_routing_tree_cut_matches_inline(false);
    assert_routing_tree_cut_matches_inline(true);
}

fn delay_bus_engine() -> SynthEngine {
    let mixer = MixerConfig {
        buses: vec![FxBusConfig {
            slots: vec![fx(
                "delay",
                &[("feedback", 0.9), ("mixPct", 100.0), ("timeMs", 250.0)],
            )],
            ..FxBusConfig::default()
        }],
        master: None,
    };
    engine("synth", MixerRoute::FxBus(0), Some(mixer))
}

/// The cut forgets the Delay line instead of zeroing it: no old echo is heard past the Time,
/// and a new note still echoes.
#[test]
fn stop_forgets_the_delay_history_and_a_new_note_still_echoes() {
    let mut engine = delay_bus_engine();
    engine.note_on(0, 60, 127, 30);
    for _ in 0..(RATE as usize / BLOCK / 2) {
        render_block(&mut engine);
    }
    assert!(peak(&render_block(&mut engine)) > 1.0e-3, "the line rings");

    engine.all_notes_off();
    render_block(&mut engine);
    for block in 0..(2 * RATE as usize / BLOCK) {
        let out = render_block(&mut engine);
        assert!(
            out.iter().all(|sample| *sample == 0.0),
            "block {block} after the cut: {}",
            peak(&out)
        );
    }

    engine.note_on(0, 60, 127, 30);
    let mut echo = 0.0_f32;
    for block in 0..(RATE as usize / BLOCK / 2) {
        let out = render_block(&mut engine);
        if block * BLOCK > RATE as usize / 4 {
            echo = echo.max(peak(&out));
        }
    }
    assert!(echo > 1.0e-3, "the new note echoes at {echo}");
}

/// As in MIDI, a note-on at velocity 0 is that note's note-off: it sounds as one, and starts
/// nothing; a tile hit at 0 starts nothing either.
#[test]
fn a_note_on_at_velocity_0_ends_its_note_and_starts_nothing() {
    for kind in KINDS {
        let mut fresh = engine(kind, MixerRoute::Direct, None);
        fresh.note_on(0, 48, 0, 60_000);
        fresh.tile_hit(0, 3, 0, 0, 0);
        let silence = render_block(&mut fresh);
        assert!(silence.iter().all(|sample| *sample == 0.0), "{kind}");

        let [zero, off] = [true, false].map(|zero| {
            let mut engine = engine(kind, MixerRoute::Direct, None);
            play(&mut engine, kind);
            let mut out = render_block(&mut engine);
            if zero {
                engine.note_on(0, 48, 0, 60_000);
            } else {
                engine.note_off(0, 48);
            }
            for _ in 0..8 {
                out.extend(render_block(&mut engine));
            }
            out
        });
        assert_eq!(zero, off, "{kind}");
    }
}
