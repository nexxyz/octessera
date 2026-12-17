//! A plucked string moving in pitch: a bend retunes it and a glide starts it on its way, neither
//! plucks it again.

use super::pluck_tests::pluck_engine;
use crate::synth::{PluckConfig, ScalarMutation};

#[test]
fn bending_a_plucked_string_down_does_not_pluck_it_again() {
    use crate::synth::pluck_string::{PluckState, PluckStringSettings, RING_LEN};
    let settings = PluckStringSettings::from(PluckConfig::default());
    let mut state = PluckState::note_on(440.0, 48_000, 69, 100, settings);
    let mut ring = [0.0; RING_LEN];
    let excitation = state.excitation_len;
    for _ in 0..=excitation + 1 {
        state.next(&mut ring);
    }
    let seed = state.seed;
    state.retune(110.0, 48_000);
    assert!(
        state.delay > excitation + 1,
        "the delay grew past the excitation"
    );
    for _ in 0..8 {
        state.next(&mut ring);
    }
    assert_eq!(state.seed, seed, "no new noise after the pluck");
}

/// The string of `to`'s pluck a frame block after it starts, gliding over 200 ms from `from` or,
/// with no `from`, played alone.
fn glided_pluck(from: Option<u8>, to: u8) -> crate::synth::pluck_string::PluckState {
    let mut engine = pluck_engine(PluckConfig::default(), 48_000);
    assert_ne!(
        engine.set_glide_unison_param(0, crate::synth::GlideUnisonParamId::GlideTimeMs, 200.0),
        ScalarMutation::Rejected
    );
    let (mut left, mut right, mut out) = (Vec::new(), Vec::new(), Vec::new());
    if let Some(from) = from {
        engine.note_on(0, from, 100, 2_000);
        engine.render_interleaved_block(4_800, &mut left, &mut right, &mut out);
    }
    engine.note_on(0, to, 100, 2_000);
    engine.render_interleaved_block(128, &mut left, &mut right, &mut out);
    let lanes = engine.synth_voice_pool.slot_lanes(0).unwrap().to_vec();
    lanes
        .into_iter()
        .filter_map(|lane| engine.synth_voice_pool.lane(lane))
        .find(|voice| voice.midi_note == to)
        .map(|voice| voice.pluck)
        .unwrap()
}

#[test]
fn a_pluck_gliding_up_excites_the_whole_string_it_starts_on() {
    let pluck = glided_pluck(Some(40), 76);
    assert!(
        pluck.excitation_len >= pluck.delay,
        "the string reads {} frames back but only {} were plucked",
        pluck.delay,
        pluck.excitation_len
    );
}

/// Gliding down starts on a shorter string than the note's own, so the pluck keeps the length
/// of the note it lands on, as when it is played alone.
#[test]
fn a_pluck_gliding_down_excites_the_string_it_lands_on() {
    let alone = glided_pluck(None, 40);
    let glided = glided_pluck(Some(76), 40);
    assert!(glided.delay < alone.delay, "it starts higher");
    assert_eq!(glided.excitation_len, alone.excitation_len);
}
