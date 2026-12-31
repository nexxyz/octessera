//! A chord the runtime stamps on one step reaches the engine through the timed event path on one
//! frame, so Glide slides it as one chord.

use super::timed_event_tests::{inline_source, SteadyOutput, BLOCK};
use super::*;
use realtime_engine::synth::GlideUnisonParamId;

const OFFSET: usize = 53;
const FIRST: [u8; 2] = [60, 64];
const SECOND: [u8; 3] = [62, 65, 67];
const SECOND_BLOCK: usize = 40;

fn glide(time_ms: f32) -> EngineEvent {
    EngineEvent::SetVoiceParam {
        instrument_slot: 0,
        generation: 0,
        param: realtime_engine::synth::VoiceParam::GlideUnison(GlideUnisonParamId::GlideTimeMs),
        value: time_ms,
    }
}

fn chord(tx: &EngineEventSender, notes: &[u8], at: Option<Instant>) {
    for note in notes {
        tx.send(EngineEvent::NoteOn {
            instrument_slot: 0,
            note: *note,
            velocity: 100,
            duration_ms: 400,
            at,
        })
        .unwrap();
    }
}

/// Both chords stamped `offset` frames into their blocks, the second's notes in `second` order
/// and each `spread` frames after the one before (0: one stamp, as one step's notes share).
fn timed_chords(time_ms: f32, offset: usize, second: [u8; 3], spread: usize) -> Vec<f32> {
    let (tx, mut source) = inline_source();
    let mut output = SteadyOutput::new();
    tx.send(glide(time_ms)).unwrap();
    let mut rendered = output.render(&mut source, 1);
    chord(&tx, &FIRST, output.at(2 * BLOCK + offset));
    for (index, note) in second.into_iter().enumerate() {
        chord(
            &tx,
            &[note],
            output.at(SECOND_BLOCK * BLOCK + offset + index * spread),
        );
    }
    rendered.extend(output.render(&mut source, SECOND_BLOCK + 40));
    assert_eq!(source.timed.late_events.count(), 0);
    rendered
}

/// Stamped on a block's first frame, the chords play exactly as notes sent straight into that
/// block.
#[test]
fn a_timed_chord_plays_as_the_same_chord_sent_into_its_block() {
    let timed = timed_chords(200.0, 0, SECOND, 0);

    let (tx, mut untimed) = inline_source();
    let mut reference = SteadyOutput::new();
    tx.send(glide(200.0)).unwrap();
    let mut expected = reference.render(&mut untimed, 2);
    chord(&tx, &FIRST, None);
    expected.extend(reference.render(&mut untimed, SECOND_BLOCK - 2));
    chord(&tx, &SECOND, None);
    expected.extend(reference.render(&mut untimed, 41));

    assert_eq!(timed, expected);
    assert_ne!(timed, timed_chords(0.0, 0, SECOND, 0), "the chord glides");
}

fn largest_difference(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f32::max)
}

/// Inside a block too, one stamp is one chord: the notes' order does not matter (beyond the
/// rounding of summing the voices in another order), as each takes its partner by pitch rank,
/// while notes a frame apart glide one after another, each from the note before.
#[test]
fn a_timed_chord_inside_a_block_glides_as_one_chord_whatever_its_note_order() {
    let mut reversed = SECOND;
    reversed.reverse();
    let rising = timed_chords(200.0, OFFSET, SECOND, 0);
    let falling = timed_chords(200.0, OFFSET, reversed, 0);
    assert!(largest_difference(&rising, &falling) < 1e-5);
    let rising_apart = timed_chords(200.0, OFFSET, SECOND, 1);
    let falling_apart = timed_chords(200.0, OFFSET, reversed, 1);
    assert!(largest_difference(&rising_apart, &falling_apart) > 1e-2);
}
