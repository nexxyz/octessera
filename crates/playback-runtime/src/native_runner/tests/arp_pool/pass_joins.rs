//! A key joining plays in the current pass only when its place is still ahead of the note the pass
//! played last, however that note's key left before it joined: a live release, a Retrig window
//! closing, or Bounce having turned at its top.

use super::*;

fn pressed(runner: &mut NativeRunner, index: usize) -> Vec<u8> {
    musical_note_ons(&press(runner, index))
        .into_iter()
        .map(|(_, note)| note)
        .collect()
}

/// At Quantize immediate a, c and d go down one by one, each sorting past the note played, so the
/// first pass plays all three; once the next pass played a and c, c is let go and b pressed, each
/// on its own: b sorts before c, which played, so it waits for the next pass and d plays next.
#[test]
fn a_key_joining_after_a_live_release_waits_when_behind_the_note_played() {
    let [a, b, c, d] = row_notes();
    let mut runner = arp_keys(ArpMode::Up, "1/16");
    runner
        .replace_layer_engine_with_config(
            0,
            NativeBehavior::Keys,
            json!({ "quantize": "immediate" }),
            None,
        )
        .unwrap();
    turns(&mut runner, 12);
    let mut played = Vec::new();
    for index in [1, 3, 4] {
        played.extend(pressed(&mut runner, index));
    }
    played.extend(notes(&turns(&mut runner, 25)));
    release(&mut runner, 3);
    played.extend(pressed(&mut runner, 2));
    played.extend(notes(&turns(&mut runner, 24)));
    assert_eq!(played, [a, c, d, a, c, d, a, b, d]);
}

/// a and d down, c joining at 24 with Retrig 1 at a Gate of 30%: c plays at 25.5 and its window
/// closes at 25.8, then b, Delayed to 27, lands just as the next turn is due; b sorts before c, so
/// it waits for the next pass and d plays next, as when c is let go.
#[test]
fn a_key_joining_as_a_retrig_window_closes_waits_when_behind_the_note_played() {
    let [a, b, c, d] = row_notes();
    let mut runner = arp_keys(ArpMode::Up, "1/64");
    let link = &mut runner.layers[0].link;
    link.arp.gate_pct = 30;
    link.set_stamp(1, "0", 1);
    link.set_stamp(2, "1/4", 0);
    for (index, stamp) in [(3, 1), (2, 2)] {
        let (x, y) = TILES[index - 1];
        link.paint_tile(x, y, stamp);
    }
    press(&mut runner, 1);
    press(&mut runner, 4);
    let mut played = turns(&mut runner, 23);
    press(&mut runner, 3);
    press(&mut runner, 2);
    played.extend(turns(&mut runner, 7));
    let ad = [a, d].repeat(4);
    assert_eq!(notes(&played), [&ad[..], &[a, c, d, a, b]].concat());
}

/// Bounce a b c has played its top, c, when d joins above it: whether c leaves as d joins or
/// stays, the pass has turned, so b plays on the way down and d waits for the next pass.
#[test]
fn bounce_once_turned_plays_a_key_joining_above_in_the_next_pass() {
    let [a, b, c, d] = row_notes();
    for (leaves, expected) in [
        (true, [a, b, c, b, a, b, d]),
        (false, [a, b, c, b, a, b, c]),
    ] {
        let mut runner = arp_keys(ArpMode::Bounce, "1/8");
        for index in [1, 2, 3] {
            press(&mut runner, index);
        }
        let mut played = turns(&mut runner, 47);
        if leaves {
            release(&mut runner, 3);
        }
        press(&mut runner, 4);
        played.extend(turns(&mut runner, 48));
        assert_eq!(notes(&played), expected, "c leaves: {leaves}");
    }
}

/// At Quantize immediate b goes down and plays its one-note pass, then a, below it, joins on the
/// same pulse: the pass is over and a is behind b, so the next pass starts from a.
#[test]
fn a_key_joining_behind_the_note_played_at_a_pass_end_waits_for_the_next_pass() {
    let [a, b, ..] = row_notes();
    let mut runner = arp_keys(ArpMode::Up, "1/16");
    runner
        .replace_layer_engine_with_config(
            0,
            NativeBehavior::Keys,
            json!({ "quantize": "immediate" }),
            None,
        )
        .unwrap();
    turns(&mut runner, 12);
    let mut played = Vec::new();
    for index in [2, 1] {
        played.extend(pressed(&mut runner, index));
    }
    played.extend(notes(&turns(&mut runner, 18)));
    assert_eq!(played, [b, a, b, a]);
}

/// At Quantize immediate a, b and c go down one by one from the first note of the Mode's order,
/// and the pass has played two notes when b is let go and pressed again before the next turn: the
/// note played last is not ahead of itself, so on Up c plays next, and on Down a does.
#[test]
fn the_note_played_last_pressed_again_waits_for_the_next_pass() {
    let [a, b, c, _] = row_notes();
    for (mode, order, expected) in [
        (ArpMode::Up, [1, 2, 3], [a, b, c, a]),
        (ArpMode::Down, [3, 2, 1], [c, b, a, c]),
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
        turns(&mut runner, 12);
        let mut played = Vec::new();
        for index in order {
            played.extend(pressed(&mut runner, index));
        }
        while played.len() < 2 {
            played.extend(notes(&turns(&mut runner, 1)));
        }
        release(&mut runner, 2);
        played.extend(pressed(&mut runner, 2));
        while played.len() < 4 {
            played.extend(notes(&turns(&mut runner, 1)));
        }
        assert_eq!(played, expected, "{mode:?}");
    }
}
