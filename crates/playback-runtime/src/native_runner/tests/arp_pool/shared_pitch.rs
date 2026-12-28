//! A tile's note, a finger's live key and a Notes In key on one pitch are each down in the Arp
//! until their own release: the pattern plays the pitch once, and a pitch move takes the tile and
//! the finger along while the Notes In key keeps its note.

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
                assert_eq!(pooled(&mut runner), [pitch], "{case}");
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

/// Two fingers in one grid row play one pitch: it stays in the pool, a Sampler's hit ringing on,
/// until both let go, whichever goes first.
#[test]
fn two_fingers_on_one_pitch_keep_it_down_until_both_let_go() {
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
        heard.extend(internal_pulses(&mut runner, 12));
        assert!(!pad_hits(&heard).is_empty());
        assert_eq!(arp_pool_keys(&runner, 0).len(), 1);
        let up = finger(&mut runner, "grid_release", first);
        assert!(pad_releases(&up).is_empty(), "{first} up");
        assert_eq!(pooled(&mut runner).len(), 1, "{first} up");
        let up = finger(&mut runner, "grid_release", last);
        assert_eq!(pad_releases(&up).len(), 1, "both up");
        assert_eq!(pooled(&mut runner), [0_u8; 0], "both up");
    }
}
