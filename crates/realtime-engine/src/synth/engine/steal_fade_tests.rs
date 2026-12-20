use super::*;
use crate::synth::steal_declick::STEAL_FADE_FRAMES;

const RATE: u32 = 48_000;
const RISING_NOTE: u8 = 37;
/// Each instrument plays its default eight voices; at the top Max Voices four fill the pool.
const SLOT_LIMIT: usize = 8;
const VOICE_CAP: usize = super::voice_budget::VOICE_POOL;
const POOL_SLOT_LIMIT: usize = crate::synth::MAX_VOICES_PER_SLOT;
const POOL_SLOTS: usize = VOICE_CAP / POOL_SLOT_LIMIT;

fn steady_slot(kind: &str) -> InstrumentSlotConfig {
    let mut synth = default_synth_config();
    synth.amp_env.attack_ms = 0.0;
    synth.amp_env.decay_ms = 0.0;
    synth.amp_env.sustain_pct = 100.0;
    synth.osc1.waveform = WaveformId::Sine;
    synth.osc2.level_pct = 0.0;
    InstrumentSlotConfig {
        fm: None,
        pluck: None,
        drum: None,
        kind: kind.into(),
        synth,
        mixer: None,
        vibrato: Default::default(),
        voicing: Default::default(),
    }
}

/// Slot 0 holds a full set of steady voices: a low sine for synth, a flat level for sampler.
/// `RISING_NOTE` plays a sample that rises slowly from silence, so it starts without a step.
fn steady_engine(kind: &str, slots: usize, velocity: u8) -> SynthEngine {
    steady_engine_with(kind, slots, velocity, SLOT_LIMIT)
}

/// Every lane full: four instruments at the top Max Voices.
fn full_pool_engine(kind: &str) -> SynthEngine {
    steady_engine_with(kind, POOL_SLOTS, full_pool_velocity(kind), POOL_SLOT_LIMIT)
}

fn steady_engine_with(kind: &str, slots: usize, velocity: u8, per_slot: usize) -> SynthEngine {
    let mut engine = SynthEngine::new(RATE);
    for slot in 0..slots {
        let mut config = steady_slot(kind);
        config.voicing.max_voices = per_slot as u8;
        engine.apply_prepared_instrument_owner(slot, prepare_instrument_slot_config(config), None);
    }
    let mut bank = SampleBankConfig::default();
    bank.slots[0].buffer = Some(SampleBuffer {
        samples: vec![0.1; RATE as usize].into(),
        channels: 1,
        sample_rate: RATE,
    });
    bank.slots[sample_slot_for_note(RISING_NOTE)].buffer = Some(SampleBuffer {
        samples: (0..RATE).map(|frame| frame as f32 * 1.0e-6).collect(),
        channels: 1,
        sample_rate: RATE,
    });
    engine.set_sample_banks(vec![bank; INSTRUMENT_SLOT_COUNT]);
    for slot in 0..slots {
        for _ in 0..per_slot {
            engine.note_on(slot as u8, 0, velocity, 50_000);
        }
    }
    engine
}

/// Quiet enough that a full pool of steady voices stays clear of the output clip.
fn full_pool_velocity(kind: &str) -> u8 {
    if kind == "sampler" {
        10
    } else {
        4
    }
}

/// The least one voice of a full pool plays, so a step against it still shows.
const FULL_POOL_VOICE_LEVEL: f32 = 0.000_5;

fn render(engine: &mut SynthEngine, frames: usize, block: bool) -> Vec<f32> {
    if block {
        let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
        engine.render_interleaved_block(frames, &mut left, &mut right, &mut out);
        left
    } else {
        (0..frames).map(|_| engine.next_stereo_sample().0).collect()
    }
}

/// The last steady sample and the largest step the steady voices make on their own.
fn warm_up(engine: &mut SynthEngine, block: bool) -> (f32, f32) {
    let warm = render(engine, 4_800, block);
    let tail = &warm[warm.len() - 256..];
    (tail[255], max_step(tail[0], &tail[1..]))
}

/// The largest sample-to-sample step from the last pre-steal frame through `after`.
fn max_step(before: f32, after: &[f32]) -> f32 {
    let mut previous = before;
    after.iter().fold(0.0_f32, |max, sample| {
        let step = (sample - previous).abs();
        previous = *sample;
        max.max(step)
    })
}

fn sounding_synth_voices(engine: &SynthEngine, slot: usize) -> usize {
    engine.synth_voice_pool.sounding_count_for_slot(slot)
}

#[test]
fn a_stolen_synth_voice_fades_in_its_lane_without_a_step_then_frees_it() {
    for block in [false, true] {
        let mut engine = steady_engine("synth", 1, 100);
        let (before, natural) = warm_up(&mut engine, block);
        let one_voice = before.abs() / SLOT_LIMIT as f32;
        assert!(one_voice > 0.005, "block={block}: steady level {before}");

        engine.note_on(0, 0, 100, 50_000);
        assert_eq!(engine.profile_snapshot().cumulative_voice_steals, 1);
        assert_eq!(engine.active_voice_count_for_slot(0), SLOT_LIMIT + 1);
        assert_eq!(sounding_synth_voices(&engine, 0), SLOT_LIMIT);
        engine.assert_voice_pool_invariants();

        let after = render(&mut engine, usize::from(STEAL_FADE_FRAMES) * 2, block);
        let step = max_step(before, &after);
        // A hard cut steps by the stolen voice's whole share in one sample.
        assert!(
            step < natural + one_voice * 0.05,
            "block={block}: step {step} against a voice of {one_voice}"
        );
        assert_eq!(engine.active_voice_count_for_slot(0), SLOT_LIMIT);
        engine.assert_voice_pool_invariants();
    }
}

#[test]
fn a_stolen_sample_voice_fades_while_the_new_note_sounds_on_its_first_frame() {
    for block in [false, true] {
        let mut engine = steady_engine("sampler", 1, 100);
        let (before, natural) = warm_up(&mut engine, block);
        let one_voice = before / SLOT_LIMIT as f32;
        assert!(one_voice > 0.005, "block={block}: steady level {before}");

        engine.note_on(0, 0, 100, 50_000);
        assert_eq!(engine.profile_snapshot().cumulative_voice_steals, 1);
        assert_eq!(engine.active_sample_voice_count_for_slot(0), SLOT_LIMIT + 1);
        let after = render(&mut engine, usize::from(STEAL_FADE_FRAMES) * 2, block);
        assert!(
            after[0] > before + one_voice * 0.9,
            "block={block}: the new note is late: {before} -> {}",
            after[0]
        );
        let step = max_step(after[0], &after[1..]);
        assert!(
            step < natural + one_voice * 0.05,
            "block={block}: step {step} against a voice of {one_voice}"
        );
        assert!((after[after.len() - 1] - before).abs() < one_voice * 0.05);
        assert_eq!(natural, 0.0);
        assert_eq!(engine.active_sample_voice_count_for_slot(0), SLOT_LIMIT);
        engine.assert_voice_pool_invariants();
    }
}

#[test]
fn a_global_budget_cut_fades_instead_of_cutting_and_counts_until_silent() {
    for block in [false, true] {
        let mut engine = steady_engine("synth", 1, 100);
        engine.apply_prepared_instrument_owner(
            1,
            prepare_instrument_slot_config(steady_slot("synth")),
            None,
        );
        engine.set_voice_stealing_mode(VoiceStealingMode::Fixed12);
        for _ in 0..4 {
            engine.note_on(1, 0, 100, 50_000);
        }
        engine.render_through_steal_fades();
        assert_eq!(engine.active_voice_count_for_slot(0), 8);
        assert_eq!(engine.active_voice_count_for_slot(1), 4);
        let steals = engine.profile_snapshot().cumulative_voice_steals;
        let (before, natural) = warm_up(&mut engine, block);
        let one_voice = before.abs() / 12.0;
        assert!(one_voice > 0.005, "block={block}: steady level {before}");

        engine.note_on(1, 0, 100, 50_000);
        assert_eq!(
            engine.profile_snapshot().cumulative_voice_steals,
            steals + 1
        );
        assert_eq!(engine.active_voice_count_for_slot(0), 8);
        assert_eq!(sounding_synth_voices(&engine, 0), 7);
        let after = render(&mut engine, usize::from(STEAL_FADE_FRAMES) * 2, block);
        let step = max_step(before, &after);
        assert!(
            step < natural + one_voice * 0.05,
            "block={block}: step {step} against a voice of {one_voice}"
        );
        assert_eq!(engine.active_voice_count_for_slot(0), 7);
        assert_eq!(engine.active_voice_count_for_slot(1), 5);
        engine.assert_voice_pool_invariants();
    }
}

#[test]
fn a_full_pool_steal_takes_the_lane_and_ramps_from_the_old_output() {
    for block in [false, true] {
        let mut engine = full_pool_engine("synth");
        assert_eq!(engine.profile_snapshot().active_synth_voices, VOICE_CAP);
        let (before, natural) = warm_up(&mut engine, block);
        let one_voice = before.abs() / VOICE_CAP as f32;
        assert!(
            one_voice > FULL_POOL_VOICE_LEVEL,
            "block={block}: steady level {before}"
        );

        engine.note_on(0, 0, full_pool_velocity("synth"), 50_000);
        assert_eq!(engine.profile_snapshot().cumulative_voice_steals, 1);
        assert_eq!(engine.profile_snapshot().active_synth_voices, VOICE_CAP);
        let after = render(&mut engine, usize::from(STEAL_FADE_FRAMES) * 2, block);
        let step = max_step(before, &after);
        // The ramp from the handed-off output adds a little to the full pool's own steps.
        assert!(
            step < natural + one_voice * 0.1,
            "block={block}: step {step} against a voice of {one_voice}"
        );
        engine.assert_voice_pool_invariants();
    }
}

/// Every lane is full once slot 0 steals its own voice into the last slot's one free lane, so
/// the last slot's next note takes a lane from another instrument.
fn cross_instrument_steal_step(kind: &str, block: bool) -> (f32, f32, f32) {
    let velocity = full_pool_velocity(kind);
    let (lanes, per_slot) = (VOICE_CAP, POOL_SLOT_LIMIT);
    let mut engine = full_pool_engine(kind);
    let last_slot = POOL_SLOTS - 1;
    let freed = if kind == "sampler" {
        let lane = engine.sample_voice_pool.slot_lanes(last_slot).unwrap()[0];
        engine.sample_voice_pool.deactivate_lane(lane)
    } else {
        let lane = engine.synth_voice_pool.slot_lanes(last_slot).unwrap()[0];
        engine.synth_voice_pool.deactivate_lane(lane)
    };
    assert!(freed);
    let (before, natural) = warm_up(&mut engine, block);
    let one_voice = before.abs() / (lanes - 1) as f32;
    assert!(
        one_voice > FULL_POOL_VOICE_LEVEL,
        "{kind} block={block}: steady level {before}"
    );

    engine.note_on(0, RISING_NOTE, velocity, 50_000);
    engine.note_on(last_slot as u8, RISING_NOTE, velocity, 50_000);
    assert_eq!(engine.profile_snapshot().cumulative_voice_steals, 2);
    let counts: Vec<usize> = (0..POOL_SLOTS)
        .map(|slot| {
            if kind == "sampler" {
                engine.active_sample_voice_count_for_slot(slot)
            } else {
                engine.active_voice_count_for_slot(slot)
            }
        })
        .collect();
    assert_eq!(counts[last_slot], per_slot, "{counts:?}");
    assert_eq!(counts.iter().sum::<usize>(), lanes);
    let after = render(&mut engine, usize::from(STEAL_FADE_FRAMES) * 2, block);
    engine.assert_voice_pool_invariants();
    (max_step(before, &after), natural, one_voice)
}

#[test]
fn a_cross_instrument_steal_in_a_full_pool_ramps_from_the_old_output() {
    for kind in ["synth", "sampler"] {
        for block in [false, true] {
            let (step, natural, one_voice) = cross_instrument_steal_step(kind, block);
            // The handed-off offset decays while slot 0 fades its own victim and two notes start.
            assert!(
                step < natural + one_voice * 0.1,
                "{kind} block={block}: step {step} against a voice of {one_voice}"
            );
        }
    }
}

fn sounding_notes(engine: &SynthEngine, slot: usize) -> Vec<u8> {
    let mut notes: Vec<u8> = engine
        .synth_voice_pool
        .slot_lanes(slot)
        .unwrap()
        .iter()
        .filter_map(|&lane| engine.synth_voice_pool.lane(lane))
        .filter(|voice| voice.active && !voice.declick.is_fading())
        .map(|voice| voice.midi_note)
        .collect();
    notes.sort_unstable();
    notes
}

fn full_instrument(release_ms: f32, attack_ms: f32) -> SynthEngine {
    let mut engine = SynthEngine::new(RATE);
    let mut slot = steady_slot("synth");
    slot.synth.amp_env.release_ms = release_ms;
    slot.synth.amp_env.attack_ms = attack_ms;
    engine.apply_prepared_instrument_owner(0, prepare_instrument_slot_config(slot), None);
    engine
}

#[test]
fn a_chord_on_a_full_instrument_of_release_tails_keeps_every_chord_note() {
    let mut engine = full_instrument(2_000.0, 5.0);
    for note in 0..SLOT_LIMIT as u8 {
        engine.note_on(0, 40 + note, 100, 5);
    }
    render(&mut engine, 4_800, true);

    for note in [60, 64, 67] {
        engine.note_on(0, note, 100, 50_000);
    }
    render(&mut engine, 128, true);

    let notes = sounding_notes(&engine, 0);
    assert_eq!(notes.len(), SLOT_LIMIT);
    assert!(notes.ends_with(&[60, 64, 67]), "{notes:?}");
    engine.assert_voice_pool_invariants();
}

#[test]
fn notes_with_attack_on_a_full_instrument_steal_the_held_notes_not_each_other() {
    let mut engine = full_instrument(10.0, 20.0);
    for note in 0..SLOT_LIMIT as u8 {
        engine.note_on(0, 40 + note, 100, 50_000);
    }
    render(&mut engine, 4_800, true);

    for note in [60, 62, 64] {
        engine.note_on(0, note, 100, 50_000);
        render(&mut engine, 128, true);
    }

    let notes = sounding_notes(&engine, 0);
    assert_eq!(notes.len(), SLOT_LIMIT);
    assert!(notes.ends_with(&[60, 62, 64]), "{notes:?}");
    engine.assert_voice_pool_invariants();
}

#[test]
fn a_live_sample_start_or_loop_change_keeps_sounding_voices_and_allocates_nothing() {
    use crate::synth::{SampleBankParamId, ScalarMutation};
    let mut engine = steady_engine("sampler", 1, 40);
    let (before, natural) = warm_up(&mut engine, false);
    let voices = engine.active_sample_voice_count_for_slot(0);
    let (mutations, allocations, _) =
        crate::synth::test_allocator::count_allocations_and_deallocations(|| {
            [
                engine.set_sample_bank_param_typed(0, SampleBankParamId::Slot1StartPct, 50.0),
                engine.set_sample_bank_param_typed(0, SampleBankParamId::Slot1Loop, 1.0),
                engine.set_sample_bank_param_typed(0, SampleBankParamId::Slot1LoopStartPct, 20.0),
                engine.set_sample_bank_param_typed(0, SampleBankParamId::Slot1LoopEndPct, 60.0),
                engine.set_sample_bank_param_typed(0, SampleBankParamId::Slot1LoopFadeMs, 40.0),
            ]
        });
    assert_eq!(mutations, [ScalarMutation::Changed; 5]);
    assert_eq!(allocations, 0);
    let playback = engine.sample_banks[0].slots[0].playback;
    assert_eq!(playback.start_pct, 50.0);
    assert_eq!(playback.loop_mode, SampleLoopMode::Forward);
    assert_eq!(
        (
            playback.loop_start_pct,
            playback.loop_end_pct,
            playback.loop_fade_ms
        ),
        (20.0, 60.0, 40.0)
    );
    assert_eq!(
        engine.set_sample_bank_param_typed(0, SampleBankParamId::Slot1LoopEndPct, 10.0),
        ScalarMutation::Changed
    );
    assert_eq!(engine.sample_banks[0].slots[0].playback.loop_end_pct, 10.0);
    assert_eq!(
        engine.set_sample_bank_param_typed(0, SampleBankParamId::Slot1LoopFadeMs, f32::NAN),
        ScalarMutation::Rejected
    );
    let after = render(&mut engine, 256, false);
    assert_eq!(engine.active_sample_voice_count_for_slot(0), voices);
    assert!(max_step(before, &after) <= natural + 1.0e-6);
    assert_eq!(
        engine.set_sample_bank_param_typed(0, SampleBankParamId::Slot1Loop, 3.0),
        ScalarMutation::Rejected
    );
}
