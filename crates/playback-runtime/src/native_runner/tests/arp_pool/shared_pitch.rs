//! Tiles and Notes In keys on one pitch are each down in the Arp until their own release, and each
//! has its own turn; a pitch move takes the tile along while the Notes In key keeps its note.

use super::super::midi_note_in::{keyboard_runner, send_note};
use super::super::tempo_modulation::set_menu_enum;
use super::*;

const TILE: (usize, usize) = (2, 2);

/// How the tile's note goes down: on the layer's step, or at once as a finger's live key.
#[derive(Clone, Copy, Debug)]
enum Tile {
    Stepped,
    Live,
}

#[derive(Clone, Copy, Debug)]
enum Holder {
    Tile,
    Key,
}

const ORDERS: [[Holder; 2]; 2] = [[Holder::Tile, Holder::Key], [Holder::Key, Holder::Tile]];

fn runner(tile: Tile) -> NativeRunner {
    let mut runner = keyboard_runner("keys");
    let quantize = match tile {
        Tile::Stepped => "step",
        Tile::Live => "immediate",
    };
    runner
        .replace_layer_engine_with_config(
            0,
            NativeBehavior::Keys,
            json!({ "quantize": quantize }),
            None,
        )
        .unwrap();
    runner.set_layer_step_rate_pulses(0, 12);
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
    let link = &mut runner.layers[0].link;
    (link.scale, link.root) = ("major".into(), "C".into());
    link.arp.mode = ArpMode::Up;
    link.arp.speed = ArpSpeed::from_wire_name("1/8").unwrap();
    runner.rebuild_menu();
    runner.refresh_all_layer_links();
    runner
}

/// The notes in the pool after a step, low to high.
fn pooled(runner: &mut NativeRunner) -> Vec<u8> {
    internal_pulses(runner, 12);
    let mut notes = arp_pool_keys(runner, 0)
        .into_iter()
        .map(|(_, pitch)| pitch)
        .collect::<Vec<_>>();
    notes.sort_unstable();
    notes
}

fn move_holder(runner: &mut NativeRunner, holder: Holder, pitch: u8, down: bool) {
    match holder {
        Holder::Tile => {
            let kind = if down { "grid_press" } else { "grid_release" };
            device_input(runner, json!({ "type": kind, "x": TILE.0, "y": TILE.1 }));
        }
        Holder::Key if down => drop(send_note(runner, [0x90, pitch, 90])),
        Holder::Key => drop(send_note(runner, [0x80, pitch, 0])),
    }
    internal_pulses(runner, 12);
}

/// The note `TILE` plays with Root at C and at D.
fn tile_notes() -> (u8, u8) {
    let mut runner = runner(Tile::Stepped);
    move_holder(&mut runner, Holder::Tile, 0, true);
    let [before] = pooled(&mut runner)[..] else {
        panic!("one note");
    };
    set_menu_enum(&mut runner, "layers.0.link.pitch.root", "D");
    let [after] = pooled(&mut runner)[..] else {
        panic!("one note");
    };
    assert_ne!(before, after);
    (before, after)
}

#[test]
fn a_notes_in_key_stays_in_the_arp_as_a_root_move_takes_a_tile_off_its_pitch() {
    let (pitch, moved) = tile_notes();
    for tile in [Tile::Stepped, Tile::Live] {
        for presses in ORDERS {
            for releases in ORDERS {
                let case = format!("{tile:?}: {presses:?} down, {releases:?} up");
                let mut runner = runner(tile);
                for holder in presses {
                    move_holder(&mut runner, holder, pitch, true);
                }
                assert_eq!(pooled(&mut runner), [pitch, pitch], "{case}");
                set_menu_enum(&mut runner, "layers.0.link.pitch.root", "D");
                let mut both = [pitch, moved];
                both.sort_unstable();
                assert_eq!(pooled(&mut runner), both, "{case}");
                move_holder(&mut runner, releases[0], pitch, false);
                let left = match releases[0] {
                    Holder::Tile => pitch,
                    Holder::Key => moved,
                };
                assert_eq!(pooled(&mut runner), [left], "{case}");
                move_holder(&mut runner, releases[1], pitch, false);
                assert_eq!(pooled(&mut runner), [0_u8; 0], "{case}");
            }
        }
    }
}

/// A finger's key on a Retrig stamp, out of the pool between two hits when a step's Off of the
/// same tile comes, comes back with its next hit and stays until the finger lets go.
#[test]
fn a_tiles_off_leaves_the_retrig_hits_still_to_come_of_the_finger_on_it() {
    let mut runner = runner(Tile::Live);
    runner.layers[0].link.stamp_every_tile("0", 1);
    runner.layers[0].link.arp.gate_pct = 30;
    device_input(
        &mut runner,
        json!({ "type": "grid_press", "x": TILE.0, "y": TILE.1 }),
    );
    let [(_, pitch)] = arp_pool_keys(&runner, 0)[..] else {
        panic!("one key");
    };
    internal_pulses(&mut runner, 5);
    assert_eq!(arp_pool_keys(&runner, 0), [], "between its hits");
    layer_event(
        &mut runner,
        0,
        TILE,
        platform_core::TileTriggerKind::Deactivate,
    );
    assert_eq!(pooled(&mut runner), [pitch]);
    move_holder(&mut runner, Holder::Tile, pitch, false);
    assert_eq!(pooled(&mut runner), [0_u8; 0]);
}

fn finger(runner: &mut NativeRunner, kind: &str, x: usize) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": kind, "x": x, "y": TILE.1 }))
}

/// Two fingers in one grid row play one pitch on two pads with one sample: each pad has its turn,
/// and each finger lets go of its own, ending what that pad still sounds, whichever goes first.
#[test]
fn two_fingers_on_one_pitch_each_let_go_of_their_own_turn() {
    for (first, last) in [(2, 3), (3, 2)] {
        let mut runner = runner(Tile::Live);
        runner.instruments[0].kind = InstrumentType::Sampler;
        runner.instruments[0].sample_assignments = [2, 3]
            .map(|x| NativePadAssignment {
                pad: Pad::of_tile(x, TILE.1),
                voice: 1,
                level: None,
                tune_semis: 0,
                tune_cents: 0,
            })
            .into();
        let mut heard = finger(&mut runner, "grid_press", 2);
        heard.extend(finger(&mut runner, "grid_press", 3));
        heard.extend(internal_pulses(&mut runner, 24));
        let pads = pad_hits(&heard)
            .iter()
            .map(|hit| hit.pad)
            .collect::<Vec<_>>();
        assert!(pads.contains(&18) && pads.contains(&19), "{pads:?}");
        assert_eq!(arp_pool_keys(&runner, 0).len(), 2);
        // A Hold Sampler's next hit of one sample ends the one before, so the last pad rings.
        let ringing = *pads.last().unwrap();
        let up = finger(&mut runner, "grid_release", first);
        let ended = pad_releases(&up)
            .iter()
            .map(|(_, pad)| *pad)
            .collect::<Vec<_>>();
        let own = Pad::of_tile(first, TILE.1).index() as u8;
        assert_eq!(
            ended,
            if own == ringing { vec![own] } else { vec![] },
            "{first} up"
        );
        assert_eq!(pooled(&mut runner).len(), 1, "{first} up");
        let up = finger(&mut runner, "grid_release", last);
        assert_eq!(pad_releases(&up).len(), 1, "both up");
        assert_eq!(pooled(&mut runner), [0_u8; 0], "both up");
    }
}

/// The layer's own event and a finger on one tile hold one turn together, which stays until both
/// let go.
#[test]
fn a_layers_event_and_a_finger_on_one_tile_hold_one_turn() {
    use platform_core::TileTriggerKind::{Activate, Deactivate};
    for finger_first in [false, true] {
        let mut runner = runner(Tile::Live);
        layer_event(&mut runner, 0, TILE, Activate);
        finger(&mut runner, "grid_press", TILE.0);
        let both = pooled(&mut runner);
        assert_eq!(both.len(), 1, "both down");
        if finger_first {
            finger(&mut runner, "grid_release", TILE.0);
        } else {
            layer_event(&mut runner, 0, TILE, Deactivate);
        }
        assert_eq!(pooled(&mut runner), both, "one up");
        if finger_first {
            layer_event(&mut runner, 0, TILE, Deactivate);
        } else {
            finger(&mut runner, "grid_release", TILE.0);
        }
        assert_eq!(pooled(&mut runner), [0_u8; 0], "both up");
    }
}
