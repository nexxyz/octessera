use super::*;
use crate::synth::{bend_position, bend_semitones, BEND_LSB, BEND_MSB};

const BLOCK: usize = 128;

fn bend_to(engine: &mut SynthEngine, slot: u8, position: u16) {
    engine.cc(slot, BEND_MSB, (position >> 7) as u8);
    engine.cc(slot, BEND_LSB, (position & 0x7F) as u8);
}

fn settle(engine: &mut SynthEngine) -> usize {
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    let mut blocks = 0;
    while engine.instrument_param_glides.bend_active {
        engine.render_interleaved_block(BLOCK, &mut left, &mut right, &mut out);
        blocks += 1;
        assert!(blocks < 200, "the bend never settled");
    }
    engine.render_interleaved_block(BLOCK, &mut left, &mut right, &mut out);
    blocks
}

fn set_kind(engine: &mut SynthEngine, kind: &str) {
    engine.set_instruments(InstrumentsConfig {
        instruments: vec![InstrumentSlotConfig {
            fm: None,
            pluck: None,
            drum: None,
            kind: kind.into(),
            synth: default_synth_config(),
            mixer: None,
            vibrato: Default::default(),
            voicing: Default::default(),
        }],
        mixer: None,
        pan_positions: DEFAULT_PAN_POSITIONS,
        master_volume: 100.0,
    });
}

fn synth_engine() -> SynthEngine {
    let mut engine = SynthEngine::new(48_000);
    set_kind(&mut engine, "synth");
    engine
}

fn first_voice_increments(engine: &mut SynthEngine) -> (f32, f32) {
    let lane = engine.synth_voice_pool.slot_lanes(0).unwrap()[0];
    let voice = engine.synth_voice_pool.lane_mut(lane).unwrap();
    (voice.osc1_inc, voice.osc2_inc)
}

#[test]
fn the_bend_position_spans_plus_and_minus_two_octaves_around_8192() {
    assert_eq!(bend_semitones(8192), 0.0);
    assert_eq!(bend_semitones(0), -24.0);
    assert!((bend_semitones(16383) - 24.0).abs() < 0.003);
    assert_eq!(bend_position(0.0), 8192);
    assert_eq!(bend_position(-24.0), 0);
    assert_eq!(bend_position(24.0), 16383);
    assert_eq!(bend_position(bend_semitones(12_345)), 12_345);
}

#[test]
fn a_synth_voice_follows_the_slot_bend_exactly_and_returns_to_its_unbent_increments() {
    let mut engine = synth_engine();
    engine.note_on(0, 60, 100, 600_000);
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    engine.render_interleaved_block(BLOCK, &mut left, &mut right, &mut out);
    let unbent = first_voice_increments(&mut engine);

    bend_to(&mut engine, 0, bend_position(2.0));
    settle(&mut engine);
    let bent = first_voice_increments(&mut engine);
    let ratio = (bend_semitones(bend_position(2.0)) / 12.0).exp2();
    assert!(
        (bent.0 / unbent.0 - ratio).abs() < 1e-5,
        "{bent:?} {unbent:?}"
    );
    assert!((bent.1 / unbent.1 - ratio).abs() < 1e-5);

    bend_to(&mut engine, 0, 8192);
    settle(&mut engine);
    assert_eq!(first_voice_increments(&mut engine), unbent);
}

#[test]
fn a_new_note_starts_at_the_slot_bend() {
    let mut engine = synth_engine();
    engine.note_on(0, 60, 100, 600_000);
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    engine.render_interleaved_block(BLOCK, &mut left, &mut right, &mut out);
    let unbent = first_voice_increments(&mut engine);
    engine.note_off(0, 60);
    bend_to(&mut engine, 0, bend_position(12.0));
    settle(&mut engine);
    engine.note_on(0, 60, 100, 600_000);
    let lanes = engine.synth_voice_pool.slot_lanes(0).unwrap().to_vec();
    let lane = *lanes.last().unwrap();
    let octave_up = engine.synth_voice_pool.lane_mut(lane).unwrap().osc1_inc;
    assert!((octave_up / unbent.0 - 2.0).abs() < 1e-4);
}

#[test]
fn a_bend_glides_over_a_handful_of_blocks_and_a_settled_slot_costs_no_glide() {
    let mut engine = synth_engine();
    bend_to(&mut engine, 0, bend_position(2.0));
    let blocks = settle(&mut engine);
    assert!((3..=40).contains(&blocks), "{blocks} blocks");
    assert_eq!(engine.mods[0].bend_st, engine.mods[0].bend_target_st);
    assert!(!engine.instrument_param_glides.bend_active);
}

#[test]
fn panic_and_stop_keep_the_bend_until_the_runtime_sends_zero() {
    let mut engine = synth_engine();
    bend_to(&mut engine, 0, bend_position(5.0));
    settle(&mut engine);
    engine.all_notes_off();
    assert!((engine.mods[0].bend_st - 5.0).abs() < 0.01);
    bend_to(&mut engine, 0, 8192);
    settle(&mut engine);
    assert_eq!(engine.mods[0].bend_st, 0.0);
}

#[test]
fn a_sample_voice_steps_by_the_bend_ratio_and_is_exactly_unbent_at_zero() {
    let mut voice = sample_voice::SampleVoice::off();
    voice.step = 1.0;
    let mut mods = InstrumentMod::new();
    let rate = crate::synth::vibrato::VibratoRate::default();
    mods.bend_st = 12.0;
    voice.follow_slot_mods(mods, &rate, 128, 48_000);
    assert_eq!(voice.bent_step(), 2.0);
    mods.bend_st = 2.0;
    voice.follow_slot_mods(mods, &rate, 128, 48_000);
    assert_eq!(voice.bent_step(), f64::from(2.0_f32 / 12.0).exp2());
    mods.bend_st = 0.0;
    voice.follow_slot_mods(mods, &rate, 128, 48_000);
    assert_eq!(voice.bent_step(), 1.0);
}

#[test]
fn a_drum_hit_follows_the_bend_ratio_and_keeps_its_sweep() {
    let mut drum = crate::synth::drum_state::DrumState::note_on(
        crate::synth::DrumConfig::default().voices[0],
        0,
        100,
        0,
        48_000,
    );
    let mut plain = drum;
    drum.bend_to(2.0);
    drum.next();
    plain.next();
    assert!((drum.phase1 - 2.0 * plain.phase1).abs() < 1e-6);
    assert!(
        drum.sweep_remaining == plain.sweep_remaining,
        "the sweep goes on"
    );
}

#[test]
fn the_forget_filter_message_clears_a_slots_latched_cc74_and_cc71_and_keeps_its_bend() {
    let mut engine = synth_engine();
    engine.cc(0, 74, 100);
    engine.cc(0, 71, 90);
    bend_to(&mut engine, 0, bend_position(3.0));
    assert!(engine.mods[0].cutoff_cc.is_some() && engine.mods[0].resonance_cc.is_some());
    engine.cc(0, crate::synth::FORGET_FILTER_CC, 74);
    engine.cc(0, crate::synth::FORGET_FILTER_CC, 71);
    assert!(engine.mods[0].cutoff_cc.is_none() && engine.mods[0].resonance_cc.is_none());
    assert!((engine.mods[0].bend_target_st - 3.0).abs() < 0.01);
}

#[test]
fn the_forget_filter_message_naming_one_cc_keeps_the_other() {
    let mut engine = synth_engine();
    engine.cc(0, 74, 100);
    engine.cc(0, 71, 90);
    engine.cc(0, crate::synth::FORGET_FILTER_CC, 74);
    assert!(engine.mods[0].cutoff_cc.is_none() && engine.mods[0].resonance_cc.is_some());
    engine.cc(0, 74, 100);
    engine.cc(0, crate::synth::FORGET_FILTER_CC, 71);
    assert!(engine.mods[0].cutoff_cc.is_some() && engine.mods[0].resonance_cc.is_none());
    engine.cc(0, 71, 90);
    engine.cc(0, crate::synth::FORGET_FILTER_CC, 0);
    assert!(
        engine.mods[0].cutoff_cc.is_some() && engine.mods[0].resonance_cc.is_some(),
        "a value naming neither CC forgets nothing"
    );
}

#[test]
fn a_bend_sent_to_a_slot_that_is_off_still_lands_so_the_next_type_starts_unbent() {
    let mut engine = synth_engine();
    bend_to(&mut engine, 0, bend_position(2.0));
    settle(&mut engine);
    set_kind(&mut engine, "none");
    bend_to(&mut engine, 0, 8192);
    settle(&mut engine);
    set_kind(&mut engine, "synth");
    assert_eq!(engine.mods[0].bend_st, 0.0);
    engine.note_on(0, 60, 100, 600_000);
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    engine.render_interleaved_block(BLOCK, &mut left, &mut right, &mut out);
    let played = first_voice_increments(&mut engine);
    let mut fresh = synth_engine();
    fresh.note_on(0, 60, 100, 600_000);
    fresh.render_interleaved_block(BLOCK, &mut left, &mut right, &mut out);
    assert_eq!(played, first_voice_increments(&mut fresh));
}
