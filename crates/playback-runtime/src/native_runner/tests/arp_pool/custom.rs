//! Custom: each turn plays the pattern's next step, a degree up from the lowest key down, as it
//! is, an octave up, a semitone down or both; an empty step rests. Degrees count semitones, the
//! layer's scale in its key, or the layer's scale built on the key down.

use super::*;
use crate::native_runner::link_arp_pattern::{PatternStep, PATTERN_STEPS};
use crate::native_runner::{ArpDegrees, ArpDirection, StepVariant};
use StepVariant::{Flat, FlatOctave, Note, Octave};

type Step = Option<(u8, StepVariant)>;

/// A Custom Arp at 1/16 over `steps` (the rest rests), Forward over all of them, on a layer in
/// Major, whose degrees 1 to 8 lie 0 2 4 5 7 9 11 12 semitones above the root.
fn custom_keys(steps: &[Step]) -> NativeRunner {
    let mut runner = arp_keys(ArpMode::Custom, "1/16");
    let pattern = &mut runner.layers[0].link.arp.pattern;
    pattern.steps = std::array::from_fn(|step| {
        steps
            .get(step)
            .copied()
            .flatten()
            .map(|(degree, variant)| PatternStep { degree, variant })
    });
    pattern.length = steps.len() as u8;
    runner
}

/// Major built on the key down (Note Key), whose degrees 1 to 8 lie 0 2 4 5 7 9 11 12 semitones
/// above it whatever the tiles' key.
fn in_major(runner: &mut NativeRunner) {
    runner.layers[0].link.scale = "major".into();
    runner.layers[0].link.arp.pattern.degrees = ArpDegrees::NoteKey;
}

/// The first four degrees a Custom Arp plays over the key `held` alone, in `scale` on `root`.
fn first_four(degrees: ArpDegrees, scale: &str, root: &str, held: u8) -> Vec<u8> {
    let mut runner = custom_keys(&[
        Some((1, Note)),
        Some((2, Note)),
        Some((3, Note)),
        Some((4, Note)),
    ]);
    let link = &mut runner.layers[0].link;
    (link.scale, link.root) = (scale.into(), root.into());
    link.arp.pattern.degrees = degrees;
    put_arp_key(&mut runner, 0, 0, held);
    notes(&turns(&mut runner, 24))
}

/// In C major with E down, Layer Key walks the key's own notes from E (E F G A), Note Key builds
/// major on E (E F# G# A) and Chromatic climbs semitones.
#[test]
fn each_degrees_setting_counts_its_own_steps_up_from_the_key() {
    assert_eq!(
        first_four(ArpDegrees::LayerKey, "major", "C", 64),
        [64, 65, 67, 69]
    );
    assert_eq!(
        first_four(ArpDegrees::NoteKey, "major", "C", 64),
        [64, 66, 68, 69]
    );
    assert_eq!(
        first_four(ArpDegrees::Chromatic, "major", "C", 64),
        [64, 65, 66, 67]
    );
}

/// In C major pentatonic with E down, Layer Key plays E G A C, Note Key E F# G# B.
#[test]
fn a_pentatonic_layer_key_skips_the_notes_outside_it() {
    let pentatonic = "major_pentatonic";
    assert_eq!(
        first_four(ArpDegrees::LayerKey, pentatonic, "C", 64),
        [64, 67, 69, 72]
    );
    assert_eq!(
        first_four(ArpDegrees::NoteKey, pentatonic, "C", 64),
        [64, 66, 68, 71]
    );
}

/// A key off the layer's scale starts Layer Key on the next scale note up: F# in C major plays
/// G A B C; Note Key starts on F# itself.
#[test]
fn layer_key_starts_a_key_off_the_scale_on_the_next_scale_note() {
    assert_eq!(
        first_four(ArpDegrees::LayerKey, "major", "C", 66),
        [67, 69, 71, 72]
    );
    assert_eq!(
        first_four(ArpDegrees::NoteKey, "major", "C", 66),
        [66, 68, 70, 71]
    );
}

/// Each step plays its degree above the lowest key down, a key pressed after a higher one
/// included: a third, an octave-up fifth, a semitone below the second, an empty step's rest and
/// a semitone below the octave, an octave up.
#[test]
fn each_step_plays_its_degree_above_the_lowest_key() {
    let [a, ..] = row_notes();
    let mut runner = custom_keys(&[
        Some((1, Note)),
        Some((3, Note)),
        Some((5, Octave)),
        Some((2, Flat)),
        None,
        Some((8, FlatOctave)),
    ]);
    press(&mut runner, 2);
    press(&mut runner, 1);
    in_major(&mut runner);
    let played = turns(&mut runner, 48);
    assert_eq!(
        notes(&played),
        [a, a + 4, a + 19, a + 1, a + 23, a],
        "the sixth step is degree 8, the octave, a semitone down and an octave up"
    );
    assert_eq!(times(&played), [12.0, 18.0, 24.0, 30.0, 42.0, 48.0]);
}

/// Forward plays steps 1 to Length, Backward Length to 1, and Ping-Pong 1 to Length and back
/// without playing either end twice.
#[test]
fn each_direction_plays_the_steps_in_its_order() {
    let [a, ..] = row_notes();
    let up = [a, a + 2, a + 4, a + 5];
    for (direction, expected) in [
        (
            ArpDirection::Forward,
            [up[0], up[1], up[2], up[3], up[0], up[1], up[2], up[3]],
        ),
        (
            ArpDirection::Backward,
            [up[3], up[2], up[1], up[0], up[3], up[2], up[1], up[0]],
        ),
        (
            ArpDirection::PingPong,
            [up[0], up[1], up[2], up[3], up[2], up[1], up[0], up[1]],
        ),
    ] {
        let mut runner = custom_keys(&[
            Some((1, Note)),
            Some((2, Note)),
            Some((3, Note)),
            Some((4, Note)),
        ]);
        runner.layers[0].link.arp.pattern.direction = direction;
        press(&mut runner, 1);
        in_major(&mut runner);
        assert_eq!(notes(&turns(&mut runner, 54)), expected, "{direction:?}");
    }
}

/// Length plays only the first steps; at Length 1 every direction repeats step 1, and Ping-Pong
/// over two steps alternates them.
#[test]
fn length_plays_only_the_first_steps() {
    let [a, ..] = row_notes();
    for (length, direction, expected) in [
        (3, ArpDirection::Forward, vec![a, a + 2, a + 4, a, a + 2]),
        (1, ArpDirection::PingPong, vec![a; 5]),
        (1, ArpDirection::Backward, vec![a; 5]),
        (2, ArpDirection::PingPong, vec![a, a + 2, a, a + 2, a]),
    ] {
        let mut runner = arp_keys(ArpMode::Custom, "1/16");
        let pattern = &mut runner.layers[0].link.arp.pattern;
        pattern.length = length;
        pattern.direction = direction;
        press(&mut runner, 1);
        in_major(&mut runner);
        assert_eq!(
            notes(&turns(&mut runner, 36)),
            expected,
            "{length} {direction:?}"
        );
    }
}

/// A lower key joining moves the root down from the next turn, and its leaving moves it back,
/// while the pattern goes on at its step: keys do not restart it.
#[test]
fn the_root_follows_the_lowest_key_and_the_steps_go_on() {
    let [a, b, ..] = row_notes();
    let mut runner = custom_keys(&[
        Some((1, Note)),
        Some((2, Note)),
        Some((3, Note)),
        Some((4, Note)),
    ]);
    press(&mut runner, 2);
    in_major(&mut runner);
    let mut played = turns(&mut runner, 18);
    press(&mut runner, 1);
    played.extend(turns(&mut runner, 12));
    release(&mut runner, 1);
    played.extend(turns(&mut runner, 12));
    assert_eq!(notes(&played), [b, b + 2, a + 4, a + 5, b, b + 2]);
}

/// A scale change while a key is down plays from the next step in the new scale: every step on
/// the third of C major over C, E, then of C natural minor, E flat.
#[test]
fn a_scale_change_plays_from_the_next_step() {
    let mut runner = super::super::midi_note_in::keyboard_runner("keys");
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.arp.mode = ArpMode::Custom;
    runner.layers[0].link.arp.pattern.steps = [Some(PatternStep {
        degree: 3,
        variant: Note,
    }); PATTERN_STEPS];
    runner.layers[0].link.scale = "major".into();
    runner.layers[0].link.root = "C".into();
    runner.rebuild_menu();
    let mut before = musical_note_ons(&super::super::midi_note_in::send_note(
        &mut runner,
        [0x90, 60, 90],
    ))
    .into_iter()
    .map(|(_, note)| note)
    .collect::<Vec<_>>();
    before.extend(notes(&turns(&mut runner, 12)));
    assert!(runner.apply_param_binding_value(
        "layers.0.link.pitch.scale",
        json!("natural_minor"),
        &mut Default::default()
    ));
    let after = notes(&turns(&mut runner, 12));
    assert_eq!(before, [64, 64, 64]);
    assert_eq!(after, [63, 63]);
}

/// A semitone below note 0 plays 0, and an octave above degree 8 of note 120 plays 127.
#[test]
fn steps_stay_inside_the_note_range() {
    let mut runner = custom_keys(&[Some((1, Flat)), Some((8, Octave))]);
    in_major(&mut runner);
    put_arp_key(&mut runner, 0, 0, 0);
    assert_eq!(notes(&turns(&mut runner, 6)), [0]);
    runner.clear_link_arp_state_for_layer(0);
    put_arp_key(&mut runner, 0, 0, 120);
    assert_eq!(notes(&turns(&mut runner, 12)), [119, 127]);
}

/// With no key down Custom plays nothing, however many steps it has.
#[test]
fn no_key_down_plays_nothing() {
    let mut runner = arp_keys(ArpMode::Custom, "1/16");
    assert_eq!(
        runner.layers[0].link.arp.pattern.length,
        PATTERN_STEPS as u8
    );
    assert!(turns(&mut runner, 48).is_empty());
    press(&mut runner, 1);
    assert!(!turns(&mut runner, 12).is_empty());
    release(&mut runner, 1);
    turns(&mut runner, 12);
    assert!(arp_pool_keys(&runner, 0).is_empty());
    assert!(turns(&mut runner, 48).is_empty());
}
