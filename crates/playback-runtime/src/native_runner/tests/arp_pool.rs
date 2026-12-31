//! The pool Arp heard at the time each note-on sounds: one turn at a time of the keys down right
//! now, in Mode order at the Arp Speed, Synced to the warped clock or Free from the first key.

use super::substep_delay::{note_on_times, quantized_keys};
use super::*;
use crate::native_runner::{ArpSpeed, ArpTiming};

mod custom;
mod cut_turns;
mod edits;
mod lanes;
mod lifetimes;
mod pads;
mod pass_joins;
mod pitch_move_tracking;
mod pitch_moves;
mod retrig_windows;
mod scans;
mod shared_pitch;
mod sources;
mod stopped;

/// A Keys layer at step quantize stepping every 12 pulses, its Arp in `mode` at `speed`.
pub(super) fn arp_keys(mode: ArpMode, speed: &str) -> NativeRunner {
    let mut runner = quantized_keys();
    let arp = &mut runner.layers[0].link.arp;
    arp.mode = mode;
    arp.speed = ArpSpeed::from_wire_name(speed).unwrap();
    runner
}

/// Four tiles whose notes rise in this order.
const TILES: [(usize, usize); 4] = [(1, 1), (2, 2), (4, 3), (6, 5)];

/// Presses the `index`th of `TILES`.
pub(super) fn press(runner: &mut NativeRunner, index: usize) -> Vec<RunnerMessage> {
    let (x, y) = TILES[index - 1];
    device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }))
}

fn release(runner: &mut NativeRunner, index: usize) {
    let (x, y) = TILES[index - 1];
    device_input(runner, json!({ "type": "grid_release", "x": x, "y": y }));
}

/// The notes `TILES` play, low to high.
fn row_notes() -> [u8; 4] {
    let mut runner = arp_keys(ArpMode::None, "1/16");
    let notes = [1, 2, 3, 4].map(|index| {
        press(&mut runner, index);
        let note = note_on_times(&mut runner, 12)[0].1;
        release(&mut runner, index);
        note_on_times(&mut runner, 12);
        note
    });
    assert!(notes.is_sorted() && notes[0] < notes[3], "{notes:?}");
    notes
}

/// When each of the next `pulses` pulses' note-ons sounds, rounded to a thousandth of a pulse.
fn turns(runner: &mut NativeRunner, pulses: u32) -> Vec<(f64, u8)> {
    note_on_times(runner, pulses)
        .into_iter()
        .map(|(time, note)| ((time * 1000.0).round() / 1000.0, note))
        .collect()
}

fn notes(turns: &[(f64, u8)]) -> Vec<u8> {
    turns.iter().map(|(_, note)| *note).collect()
}

fn times(turns: &[(f64, u8)]) -> Vec<f64> {
    turns.iter().map(|(time, _)| *time).collect()
}

/// A chord held down from the step at pulse 12 plays one key a turn every 1/16, in Mode order.
#[test]
fn a_held_chord_plays_one_key_a_turn_in_mode_order() {
    let [a, b, c, _] = row_notes();
    for (mode, expected) in [
        (ArpMode::Up, vec![a, b, c, a, b, c]),
        (ArpMode::Down, vec![c, b, a, c, b, a]),
        (ArpMode::Bounce, vec![a, b, c, b, a, b]),
        (ArpMode::OutsideIn, vec![a, c, b, a, c, b]),
        (ArpMode::Strum, vec![a, b, c, a, b, c]),
    ] {
        let mut runner = arp_keys(mode, "1/16");
        for x in [2, 3, 1] {
            press(&mut runner, x);
        }
        let played = turns(&mut runner, 42);
        assert_eq!(notes(&played), expected, "{mode:?}");
        assert_eq!(
            times(&played),
            [12.0, 18.0, 24.0, 30.0, 36.0, 42.0],
            "{mode:?}"
        );
    }
}

/// Direct and Chord Strike strike every key down on each turn; keys a step presses together join
/// in the order the behavior plays them.
#[test]
fn direct_and_chord_strike_strike_the_whole_pool_each_turn() {
    let [a, b, c, _] = row_notes();
    for mode in [ArpMode::Direct, ArpMode::ChordStrike] {
        let chord = [a, b, c];
        let mut runner = arp_keys(mode, "1/8");
        for x in [2, 3, 1] {
            press(&mut runner, x);
        }
        let played = turns(&mut runner, 24);
        assert_eq!(notes(&played), [chord, chord].concat(), "{mode:?}");
        assert_eq!(
            times(&played),
            [12.0, 12.0, 12.0, 24.0, 24.0, 24.0],
            "{mode:?}"
        );
    }
}

/// Octaves adds each key's octaves before the Mode orders the pool; Octave Spread keeps each
/// key with its own.
#[test]
fn octaves_extend_the_pool_before_the_mode_orders_it() {
    let [a, b, ..] = row_notes();
    for (mode, expected) in [
        (ArpMode::Up, [a, b, a + 12, b + 12]),
        (ArpMode::OctaveSpread, [a, a + 12, b, b + 12]),
    ] {
        let mut runner = arp_keys(mode, "1/16");
        runner.layers[0].link.arp.octave_spread = 1;
        press(&mut runner, 2);
        press(&mut runner, 1);
        assert_eq!(notes(&turns(&mut runner, 30)), expected, "{mode:?}");
    }
}

/// A key joining mid-pattern takes its place in the order and the pattern goes on from where it
/// was; a key leaving does the same, and nothing starts over.
#[test]
fn a_key_joining_or_leaving_keeps_the_patterns_place() {
    let [a, b, c, d] = row_notes();
    let mut runner = arp_keys(ArpMode::Up, "1/16");
    press(&mut runner, 1);
    press(&mut runner, 3);
    let mut played = turns(&mut runner, 18);
    press(&mut runner, 2);
    played.extend(turns(&mut runner, 18));
    release(&mut runner, 1);
    press(&mut runner, 4);
    played.extend(turns(&mut runner, 24));
    // 12 a, 18 c ends the pass; b joins at 24, where a new pass plays a b c and starts again at
    // 42 with a. At 48 a leaves and d joins: the pass goes on from b, its next note.
    assert_eq!(notes(&played), [a, c, a, b, c, a, b, c, d]);
}

/// Two fingers down on one pulse, the first already playing its turn there: the second key's
/// notes whose places are still ahead in that pass play in it, even when the pass was over, as a
/// single note's is; the next pass starts from its first note with the new key in its place.
#[test]
fn a_key_joining_after_the_first_turn_plays_in_that_pass() {
    let [a, b, ..] = row_notes();
    for (mode, octaves, expected) in [
        (
            ArpMode::Up,
            2,
            vec![a, b, a + 12, b + 12, a + 24, b + 24, a, b],
        ),
        (ArpMode::Up, 0, vec![a, b, a, b, a]),
        (ArpMode::Down, 1, vec![a + 12, b, a, b + 12, a + 12, b, a]),
        (ArpMode::Bounce, 1, vec![a, b, a + 12, b + 12, a + 12, b, a]),
        (ArpMode::OctaveSpread, 1, vec![a, a + 12, b, b + 12, a]),
        (ArpMode::OutsideIn, 1, vec![a, b + 12, b, a + 12, a]),
        (ArpMode::Strum, 1, vec![a, a + 12, b, b + 12, a, a + 12]),
    ] {
        let mut runner = arp_keys(mode, "1/16");
        runner
            .replace_layer_engine_with_config(
                0,
                NativeBehavior::Keys,
                json!({ "quantize": "immediate" }),
                None,
            )
            .unwrap();
        runner.layers[0].link.arp.octave_spread = octaves;
        turns(&mut runner, 12);
        let mut played = Vec::new();
        for index in 1..=2 {
            played.extend(musical_note_ons(&press(&mut runner, index)));
        }
        let mut played = played.into_iter().map(|(_, note)| note).collect::<Vec<_>>();
        played.extend(notes(&turns(&mut runner, 6 * expected.len() as u32)));
        played.truncate(expected.len());
        assert_eq!(played, expected, "{mode:?} Octaves {octaves}");
    }
}

/// The key played last leaves as another joins at one step: the new key plays in that pass only
/// when it sorts past the note that played, on its leg's way, even though that note left; one
/// that sorts before it waits for its place in the next pass (on Bounce the way down).
#[test]
fn a_key_joining_as_the_key_played_last_leaves_plays_in_the_pass_only_if_ahead() {
    let [a, b, c, d] = row_notes();
    for (mode, held, leaves, joins, expected) in [
        (ArpMode::Up, [1, 3, 4], 3, 2, [a, c, d, a, b, d]),
        (ArpMode::Down, [1, 2, 4], 2, 3, [d, b, a, d, c, a]),
        (ArpMode::Bounce, [1, 3, 4], 3, 2, [a, c, d, b, a, b]),
        (ArpMode::Up, [1, 2, 4], 2, 3, [a, b, c, d, a, c]),
        (ArpMode::Down, [1, 3, 4], 3, 2, [d, c, b, a, d, b]),
    ] {
        let mut runner = arp_keys(mode, "1/16");
        for x in held {
            press(&mut runner, x);
        }
        let mut played = turns(&mut runner, 23);
        release(&mut runner, leaves);
        press(&mut runner, joins);
        played.extend(turns(&mut runner, 24));
        assert_eq!(notes(&played), expected, "{mode:?} {held:?}");
    }
}

/// The key due next and an earlier one let go together at a step: the pattern goes on from the
/// next key still down, d, rather than starting a new pass that plays b again.
#[test]
fn the_next_key_leaving_with_an_earlier_one_plays_the_next_key_still_down() {
    let [a, b, _, d] = row_notes();
    let mut runner = arp_keys(ArpMode::Up, "1/16");
    for x in [1, 2, 3, 4] {
        press(&mut runner, x);
    }
    let mut played = turns(&mut runner, 23);
    release(&mut runner, 1);
    release(&mut runner, 3);
    played.extend(turns(&mut runner, 13));
    assert_eq!(notes(&played), [a, b, d, b, d]);
}

/// Bounce on its way down goes on down from the next key still down when the key due next
/// leaves, rather than replaying the way up.
#[test]
fn bounce_keeps_its_leg_when_the_key_due_next_leaves() {
    let [a, b, c, d] = row_notes();
    let mut runner = arp_keys(ArpMode::Bounce, "1/16");
    for x in [1, 2, 3, 4] {
        press(&mut runner, x);
    }
    let mut played = turns(&mut runner, 35);
    release(&mut runner, 3);
    played.extend(turns(&mut runner, 24));
    assert_eq!(notes(&played), [a, b, c, d, b, a, b, d]);
}

/// Bounce on its way up turns at the new top when its top note leaves just as it is due, so the
/// note before it does not play twice in a row.
#[test]
fn bounce_turns_at_the_new_top_when_the_top_note_due_leaves() {
    let [a, b, c, _] = row_notes();
    let mut runner = arp_keys(ArpMode::Bounce, "1/8");
    for x in [1, 2, 3, 4] {
        press(&mut runner, x);
    }
    let mut played = turns(&mut runner, 47);
    release(&mut runner, 4);
    played.extend(turns(&mut runner, 48));
    assert_eq!(notes(&played), [a, b, c, b, a, b, c]);
}

/// Bounce whose top note leaves once it played goes on down from the new top, which it has not
/// just played.
#[test]
fn bounce_goes_down_from_the_new_top_when_the_top_note_played_leaves() {
    let [a, b, c, d] = row_notes();
    let mut runner = arp_keys(ArpMode::Bounce, "1/16");
    for x in [1, 2, 3, 4] {
        press(&mut runner, x);
    }
    let mut played = turns(&mut runner, 35);
    release(&mut runner, 4);
    played.extend(turns(&mut runner, 24));
    assert_eq!(notes(&played), [a, b, c, d, c, b, a, b]);
}

/// Bounce whose bottom note leaves just as a new pass starts with it turns at the new bottom,
/// so the note before it does not play twice in a row.
#[test]
fn bounce_turns_at_the_new_bottom_when_the_bottom_note_due_leaves() {
    let [a, b, c, d] = row_notes();
    let mut runner = arp_keys(ArpMode::Bounce, "1/16");
    for x in [1, 2, 3, 4] {
        press(&mut runner, x);
    }
    let mut played = turns(&mut runner, 47);
    release(&mut runner, 1);
    played.extend(turns(&mut runner, 24));
    assert_eq!(notes(&played), [a, b, c, d, c, b, c, d, c, b]);
}

/// Bounce on its way up goes on climbing past a key that joins above its top note just as that
/// note is due, rather than turning down at once.
#[test]
fn bounce_climbs_on_to_a_key_joining_above_the_top_note_due() {
    let [a, b, c, d] = row_notes();
    let mut runner = arp_keys(ArpMode::Bounce, "1/16");
    for x in [1, 2, 3] {
        press(&mut runner, x);
    }
    let mut played = turns(&mut runner, 23);
    press(&mut runner, 4);
    played.extend(turns(&mut runner, 24));
    assert_eq!(notes(&played), [a, b, c, d, c, b]);
}

/// A pool that emptied starts its pattern again from its first note.
#[test]
fn an_empty_pool_starts_its_pattern_again() {
    let [a, b, c, _] = row_notes();
    let mut runner = arp_keys(ArpMode::Up, "1/16");
    for x in [1, 2, 3] {
        press(&mut runner, x);
    }
    let mut played = turns(&mut runner, 18);
    for x in [1, 2, 3] {
        release(&mut runner, x);
    }
    played.extend(turns(&mut runner, 12));
    for x in [1, 2, 3] {
        press(&mut runner, x);
    }
    played.extend(turns(&mut runner, 12));
    assert_eq!(notes(&played), [a, b, a, b]);
    let _ = c;
}

/// Synced turns fall every Speed counted from Play, swung like the layer; Free ones start with
/// the first key into an empty pool.
#[test]
fn synced_turns_count_from_play_and_free_ones_start_with_the_first_key() {
    for (timing, expected) in [
        (ArpTiming::Synced, [16.0, 24.0, 32.0, 40.0]),
        (ArpTiming::Free, [12.0, 20.0, 28.0, 36.0]),
    ] {
        let mut runner = arp_keys(ArpMode::Up, "1/8T");
        runner.layers[0].link.arp.timing = timing;
        press(&mut runner, 2);
        assert_eq!(times(&turns(&mut runner, 41)), expected, "{timing:?}");
    }
}

/// Every Speed plays a turn each note value, triplets and turns shorter than a step included.
#[test]
fn every_speed_plays_a_turn_each_note_value() {
    for speed in ArpSpeed::ALL {
        let mut runner = arp_keys(ArpMode::Up, speed.wire_name());
        runner.layers[0].link.arp.timing = ArpTiming::Free;
        press(&mut runner, 2);
        let pulses = 96;
        let period = speed.positions() as f64 / link_step_span::POSITIONS_PER_PULSE as f64;
        let expected = (0..)
            .map(|turn| 12.0 + turn as f64 * period)
            .take_while(|time| *time <= f64::from(pulses))
            .collect::<Vec<_>>();
        assert_eq!(
            times(&turns(&mut runner, pulses)),
            expected,
            "{}",
            speed.wire_name()
        );
    }
}

/// Each turn of a pitched key lasts the Gate of a turn at the tempo.
#[test]
fn a_pitched_turn_lasts_the_gate_of_its_speed() {
    let mut runner = arp_keys(ArpMode::Up, "1/8");
    runner.layers[0].link.arp.gate_pct = 50;
    press(&mut runner, 2);
    let messages = pulse_by_pulse(&mut runner, 13);
    let lengths = routed_events(&messages, false)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { duration_ms, .. } => Some(duration_ms),
            _ => None,
        })
        .collect::<Vec<_>>();
    let eighth_ms = 60_000.0 / runner.clock_bpm() / 2.0;
    assert_eq!(lengths, [Some((eighth_ms / 2.0) as u32)]);
}

/// Rotating starts each pass one place on; Random plays every key once a pass in an order of its
/// own each pass, drawn from the layer's seeded or unseeded stream as Seeded says.
#[test]
fn rotating_and_random_turn_each_pass_anew() {
    let [a, b, c, _] = row_notes();
    let mut runner = arp_keys(ArpMode::Rotating, "1/32");
    for index in [1, 2, 3] {
        press(&mut runner, index);
    }
    assert_eq!(notes(&turns(&mut runner, 36)), [a, b, c, b, c, a, c, a, b]);

    for seeded in [false, true] {
        let mut runner = arp_keys(ArpMode::Random, "1/32");
        runner.layers[0].link.seeded = seeded;
        let streams = |runner: &mut NativeRunner| {
            [
                *runner.arp_random_state_mut(0, false),
                *runner.arp_random_state_mut(0, true),
            ]
        };
        let before = streams(&mut runner);
        for index in [1, 2, 3] {
            press(&mut runner, index);
        }
        let played = notes(&turns(&mut runner, 12 + 3 * 3 * 20 - 3));
        let passes = played.chunks(3).collect::<Vec<_>>();
        assert_eq!(passes.len(), 20);
        for pass in &passes {
            let mut keys = pass.to_vec();
            keys.sort_unstable();
            assert_eq!(keys, [a, b, c], "every key once a pass: {pass:?}");
        }
        let orders = passes.iter().collect::<std::collections::BTreeSet<_>>();
        assert!(orders.len() > 2, "{orders:?}");
        let after = streams(&mut runner);
        assert_eq!(before[0] != after[0], !seeded, "seeded {seeded}");
        assert_eq!(before[1] != after[1], seeded, "seeded {seeded}");
    }
}

/// An Off and an On landing at one instant leave the pool full the whole time: the pattern keeps
/// its place and a Free pool's count keeps going, as only an empty pool starts them again.
#[test]
fn a_key_swapped_for_another_at_one_instant_keeps_the_free_count() {
    let [a, b, ..] = row_notes();
    let mut runner = arp_keys(ArpMode::Up, "1/8T");
    runner.layers[0].link.arp.timing = ArpTiming::Free;
    press(&mut runner, 1);
    let mut played = turns(&mut runner, 13);
    release(&mut runner, 1);
    press(&mut runner, 2);
    played.extend(turns(&mut runner, 30));
    assert_eq!(played, [(12.0, a), (20.0, a), (28.0, b), (36.0, b)]);
}

/// A Speed edit while keys are down plays from the next turn of the new Speed, not after the one
/// the old Speed had waiting.
#[test]
fn a_speed_edit_retimes_the_next_turn() {
    let mut runner = arp_keys(ArpMode::Up, "1/1");
    press(&mut runner, 2);
    assert!(turns(&mut runner, 13).is_empty(), "the next 1/1 is at 96");
    assert!(runner.apply_param_binding_value(
        "layers.0.link.arp.speed",
        json!("1/16"),
        &mut Default::default()
    ));
    assert_eq!(times(&turns(&mut runner, 24)), [18.0, 24.0, 30.0, 36.0]);
}
