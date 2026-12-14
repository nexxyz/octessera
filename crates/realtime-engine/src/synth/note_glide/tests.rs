use super::*;

const RATE: u32 = 48_000;

fn config(time_ms: f32, mode: GlideMode) -> GlideConfig {
    GlideConfig { time_ms, mode }
}

/// Plays `chords` one frame apart and returns each note's glide source, chord by chord.
fn sources(mode: GlideMode, held: bool, chords: &[&[f32]]) -> Vec<Vec<Option<f32>>> {
    let mut tracker = GlideChords::default();
    chords
        .iter()
        .enumerate()
        .map(|(clock, chord)| {
            for pitch in *chord {
                tracker.note_on(clock as u64, *pitch, mode, || held);
            }
            chord
                .iter()
                .map(|pitch| tracker.source_st(*pitch))
                .collect()
        })
        .collect()
}

#[test]
fn a_slide_falls_linearly_in_semitones_to_the_note_over_glide_time() {
    let mut glide = GlideVoice::start(-12.0, &config(100.0, GlideMode::Always), RATE);
    let frames = (0.1 * RATE as f32) as usize;
    let mut offsets = Vec::new();
    while glide.is_active() {
        offsets.push(glide.next_block_st(480));
    }
    assert_eq!(offsets.len(), frames / 480);
    for (block, offset) in offsets.iter().enumerate() {
        let expected = -12.0 * (1.0 - (block * 480) as f32 / frames as f32);
        assert!((offset - expected).abs() < 1e-5, "{block}: {offset}");
    }
    assert_eq!(with_glide_st(0.5, &mut glide, 480), 0.5);
}

#[test]
fn glide_time_zero_or_no_interval_never_slides() {
    assert!(!GlideVoice::start(7.0, &config(0.0, GlideMode::Always), RATE).is_active());
    assert!(!GlideVoice::start(0.0, &config(200.0, GlideMode::Always), RATE).is_active());
    assert!(!config(0.0, GlideMode::Always).is_active());
}

#[test]
fn a_melody_slides_from_the_previous_note() {
    assert_eq!(
        sources(GlideMode::Always, false, &[&[60.0], &[64.0], &[57.0]]),
        [vec![None], vec![Some(60.0)], vec![Some(64.0)]]
    );
}

#[test]
fn two_notes_to_three_match_in_pitch_order_and_the_extra_takes_the_nearest() {
    let chords = sources(
        GlideMode::Always,
        false,
        &[&[60.0, 67.0], &[72.0, 62.0, 65.0]],
    );
    assert_eq!(chords[1], [Some(67.0), Some(60.0), Some(67.0)]);
    let chords = sources(
        GlideMode::Always,
        false,
        &[&[60.0, 67.0], &[55.0, 59.0, 74.0]],
    );
    assert_eq!(chords[1], [Some(60.0), Some(67.0), Some(67.0)]);
}

#[test]
fn three_notes_to_one_slides_from_the_nearest_and_three_to_two_keep_order() {
    let chords = sources(GlideMode::Always, false, &[&[60.0, 64.0, 67.0], &[66.0]]);
    assert_eq!(chords[1], [Some(67.0)]);
    let chords = sources(
        GlideMode::Always,
        false,
        &[&[60.0, 64.0, 67.0], &[72.0, 48.0]],
    );
    assert_eq!(chords[1], [Some(64.0), Some(60.0)]);
}

#[test]
fn legato_glides_only_from_a_held_note_and_always_glides_when_detached() {
    let detached = sources(GlideMode::Legato, false, &[&[60.0], &[64.0]]);
    assert_eq!(detached[1], [None]);
    let held = sources(GlideMode::Legato, true, &[&[60.0], &[64.0]]);
    assert_eq!(held[1], [Some(60.0)]);
    let always = sources(GlideMode::Always, false, &[&[60.0], &[64.0]]);
    assert_eq!(always[1], [Some(60.0)]);
}

#[test]
fn the_mode_rows_set_legato_and_always() {
    let mut glide = GlideConfig::default();
    assert_eq!(glide.set_legato(1.0), ScalarMutation::Changed);
    assert_eq!(glide.mode, GlideMode::Legato);
    assert_eq!(glide.set_legato(1.0), ScalarMutation::Unchanged);
    assert_eq!(glide.set_time_ms(5000.0), ScalarMutation::Changed);
    assert_eq!(glide.time_ms, GLIDE_TIME_MS_MAX);
    assert_eq!(glide.set_time_ms(f32::INFINITY), ScalarMutation::Rejected);
}
