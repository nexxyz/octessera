//! An event whose intensity the layer's Offset brings to 0, on every path a tile plays by: as a
//! MIDI note-on at velocity 0 it starts no note and ends only its own tile's.

use super::intensity::{intent_at, on_at, ons_at, velocities};
use super::key_model::keys_layers;
use super::scan_events::{scan_layer, scan_runner, set_actions};
use super::*;
use crate::runtime::MidiNote;
use platform_core::MusicalEvent;

fn silence(runner: &mut NativeRunner) {
    runner.layers[0].link.intensity.offset = -127;
    runner.refresh_all_layer_links();
}

/// Plays layer 1 on by `steps`, one at a time, as each step's notes sound at its own pulse.
fn play_steps(runner: &mut NativeRunner, steps: usize) {
    let step = runner.step_pulses_for_layer(0);
    for _ in 0..steps {
        internal_pulses(runner, step);
    }
}

#[test]
fn an_event_at_intensity_0_starts_no_note_and_ends_its_tiles_note() {
    let mut runner = keys_layers(true);
    let on = on_at(&mut runner, (2, 3), 96);
    let Some(&MusicalEvent::NoteOn { note, .. }) = on.last() else {
        panic!("no note-on in {on:?}");
    };
    silence(&mut runner);
    let silenced = on_at(&mut runner, (2, 3), 96);
    assert!(velocities(&silenced).is_empty(), "{silenced:?}");
    assert!(
        silenced
            .iter()
            .any(|event| matches!(event, MusicalEvent::NoteOff { note: off, .. } if *off == note)),
        "{silenced:?}"
    );
    assert!(velocities(&on_at(&mut runner, (2, 3), 96)).is_empty());
}

/// Two tiles on one pitch in one step: the silent one's release goes before the other's press,
/// so the pitch still sounds.
#[test]
fn a_silent_tiles_release_lets_another_tiles_press_of_its_pitch_sound() {
    let mut runner = keys_layers(true);
    runner.layers[0].link.x.pitch_steps = 0;
    runner.layers[0].link.intensity.offset = -40;
    runner.refresh_all_layer_links();
    let played = ons_at(&mut runner, &[((2, 3), 96), ((5, 3), 30)]);
    let on = played
        .iter()
        .rposition(|event| matches!(event, MusicalEvent::NoteOn { .. }))
        .unwrap_or_else(|| panic!("no note-on in {played:?}"));
    assert!(
        !played[on..]
            .iter()
            .any(|event| matches!(event, MusicalEvent::NoteOff { .. })),
        "{played:?}"
    );
    assert_eq!(velocities(&played), [56]);
}

#[test]
fn a_silent_tile_never_joins_the_arp() {
    let mut runner = keys_layers(false);
    runner.layers[0].link.arp.mode = ArpMode::Up;
    silence(&mut runner);
    assert!(velocities(&ons_at(&mut runner, &[((2, 3), 96)])).is_empty());
    assert!(runner.link_arp.pools[0]
        .iter()
        .all(|pool| pool.keys.is_empty()));
}

/// The note-ons and note-offs a Retrig-stamped scan of one lit column plays over two laps.
fn retrig_scan(offset: Option<i32>) -> Vec<MusicalEvent> {
    let mut runner = scan_runner("hold", &[1]);
    set_actions(
        &mut runner,
        0,
        [
            TriggerAction::NoteOn,
            TriggerAction::None,
            TriggerAction::NoteOff,
        ],
    );
    runner.layers[0].link.stamp_every_tile("0", 2);
    runner.refresh_all_layer_links();
    if let Some(offset) = offset {
        assert!(runner.apply_param_binding_value(
            "layers.0.link.intensity.offset",
            json!(offset),
            &mut Default::default(),
        ));
        runner.refresh_all_layer_links();
    }
    let pulses = 2 * GRID_WIDTH as u32 * runner.step_pulses_for_layer(0);
    (0..pulses)
        .flat_map(|_| internal_pulses(&mut runner, 1))
        .filter_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => Some(events),
            _ => None,
        })
        .flatten()
        .filter(|event| !matches!(event, MusicalEvent::Cc { .. }))
        .collect()
}

#[test]
fn a_scan_and_its_retrig_copies_play_the_default_intensity_as_before_and_no_note_at_0() {
    let plain = retrig_scan(None);
    assert!(velocities(&plain).len() >= 6, "{plain:?}");
    assert!(velocities(&plain).iter().all(|velocity| *velocity == 96));
    let silent = retrig_scan(Some(-127));
    assert!(velocities(&silent).is_empty(), "{silent:?}");
}

fn note_events(messages: &[RunnerMessage]) -> Vec<MusicalEvent> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => Some(events.clone()),
            _ => None,
        })
        .flatten()
        .filter(|event| !matches!(event, MusicalEvent::Cc { .. }))
        .collect()
}

/// A Notes In key at intensity 0 is that key's key-up: it lets up the key's note and plays none.
#[test]
fn a_notes_in_key_at_intensity_0_lets_up_its_own_note() {
    let mut runner = keys_layers(true);
    runner.test_set_midi_enabled(true);
    runner.midi.notes_in = true;
    let key = |velocity| MidiNote {
        channel: 0,
        note: 60,
        velocity,
    };
    let down = note_events(&runner.send_midi_note(key(70)).unwrap());
    assert_eq!(velocities(&down), [70]);
    silence(&mut runner);
    let silenced = note_events(&runner.send_midi_note(key(70)).unwrap());
    assert!(velocities(&silenced).is_empty(), "{silenced:?}");
    assert!(
        silenced
            .iter()
            .any(|event| matches!(event, MusicalEvent::NoteOff { note: 60, .. })),
        "{silenced:?}"
    );
    assert!(note_events(&runner.send_midi_note(key(0)).unwrap()).is_empty());
}

/// On a Life layer whose Hold keeps its notes sounding, a press at intensity 0 on a lit tile
/// ends that tile's note at once; its Off at the next step then has nothing left to end.
#[test]
fn a_live_press_at_intensity_0_ends_the_note_its_tile_holds() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .edit_menu_key("instruments.0.noteBehavior", 1)
        .unwrap();
    runner.layers[0].link.stable.action = TriggerAction::NoteOn;
    runner.refresh_all_layer_links();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0].link.note_preview = true;
    let step = runner.step_pulses_for_layer(0);
    let played = (0..step)
        .flat_map(|_| note_events(&internal_pulses(&mut runner, 1)))
        .collect::<Vec<_>>();
    let lit = runner.layers[0].engine.model().unwrap().tiles;
    let index = lit.iter().position(|lit| *lit).expect("a lit tile");
    let tile = (index % GRID_WIDTH, index / GRID_WIDTH);
    let mapping = runner.mapping_config_for_layer(0);
    let ons =
        platform_core::map_intents_to_musical_events(&[intent_at(&runner, tile, 96)], &mapping)
            .events;
    let Some(&MusicalEvent::NoteOn { note, .. }) = ons.first() else {
        panic!("no note-on in {ons:?}");
    };
    assert!(
        played
            .iter()
            .any(|event| matches!(event, MusicalEvent::NoteOn { note: on, .. } if *on == note)),
        "{played:?}"
    );
    silence(&mut runner);
    let press = note_events(&device_input(
        &mut runner,
        json!({ "type": "grid_press", "x": tile.0, "y": tile.1 }),
    ));
    assert!(velocities(&press).is_empty(), "{press:?}");
    assert!(
        press
            .iter()
            .any(|event| matches!(event, MusicalEvent::NoteOff { note: off, .. } if *off == note)),
        "{press:?}"
    );
}

/// On a scanning Keys layer whose row plays one pitch, a finger holding tile 6's note and a tap
/// at intensity 0 on tile 5, which has no note of its own sounding: the tap plays no note-off,
/// so the finger's note sounds on.
#[test]
fn a_silent_tap_on_a_scan_ends_no_other_tiles_note_of_its_pitch() {
    let mut runner = keys_layers(true);
    scan_layer(&mut runner, 0);
    runner.layers[0].link.x.pitch_steps = 0;
    runner.layers[0].link.y.pitch_steps = 0;
    runner.refresh_all_layer_links();
    let finger = |x: usize, down: bool| {
        let kind = if down { "grid_press" } else { "grid_release" };
        json!({ "type": kind, "x": x, "y": 2 })
    };
    let held = note_events(&device_input(&mut runner, finger(6, true)));
    let Some(&MusicalEvent::NoteOn { note, .. }) = held.last() else {
        panic!("the finger plays nothing: {held:?}");
    };
    silence(&mut runner);
    let tap = [
        note_events(&device_input(&mut runner, finger(5, true))),
        note_events(&device_input(&mut runner, finger(5, false))),
    ]
    .concat();
    assert!(
        !tap.iter()
            .any(|event| matches!(event, MusicalEvent::NoteOff { note: off, .. } if *off == note)),
        "{tap:?}"
    );
    assert!(runner.held_keys.held(0).contains(&note));
}

/// A live press plays On and its release Off whatever Stays On and Tile Off do, so a tile tapped
/// and let go has no note left: a press of it at intensity 0 leaves another tile's note alone.
#[test]
fn a_silent_press_of_a_tile_let_go_ends_no_other_tiles_note_whatever_the_other_rows_do() {
    let (on, off, none) = (
        TriggerAction::NoteOn,
        TriggerAction::NoteOff,
        TriggerAction::None,
    );
    for actions in [[on, none, off], [on, none, none]] {
        let mut runner = keys_layers(true);
        runner.layers[0].link.x.pitch_steps = 0;
        set_actions(&mut runner, 0, actions);
        runner.refresh_all_layer_links();
        finger(&mut runner, 2, true);
        finger(&mut runner, 2, false);
        let held = finger(&mut runner, 5, true);
        let Some(&MusicalEvent::NoteOn { note, .. }) = held.last() else {
            panic!("{actions:?}: the finger plays nothing: {held:?}");
        };
        silence(&mut runner);
        let press = finger(&mut runner, 2, true);
        assert!(press.is_empty(), "{actions:?}: {press:?}");
        assert!(runner.held_keys.held(0).contains(&note), "{actions:?}");
    }
}

fn finger(runner: &mut NativeRunner, x: usize, down: bool) -> Vec<MusicalEvent> {
    let kind = if down { "grid_press" } else { "grid_release" };
    note_events(&device_input(
        runner,
        json!({ "type": kind, "x": x, "y": 2 }),
    ))
}

/// With tile 2 let go and its note ended, holds tile 5 on the same pitch: a press of tile 2 at
/// intensity 0 plays nothing.
fn assert_silent_press_leaves_the_held_tile(runner: &mut NativeRunner, what: &str) {
    let held = finger(runner, 5, true);
    let Some(&MusicalEvent::NoteOn { note, .. }) = held.last() else {
        panic!("{what}: the finger plays nothing: {held:?}");
    };
    silence(runner);
    let press = finger(runner, 2, true);
    assert!(press.is_empty(), "{what}: {press:?}");
    assert!(runner.held_keys.held(0).contains(&note), "{what}");
}

/// Turning Note Mapping's Mode to Stamp unstamps every tile, one a finger holds or a step played
/// too, so a release then names no pitch, but the tile's note has ended all the same.
#[test]
fn a_silent_press_of_a_tile_let_go_while_unstamped_ends_no_other_tiles_note() {
    for step_quantize in [false, true] {
        let what = format!("step quantize {step_quantize}");
        let mut runner = keys_layers(true);
        runner.layers[0].link.x.pitch_steps = 0;
        runner.refresh_all_layer_links();
        let step = runner.step_pulses_for_layer(0);
        let quantize = "layers.0.build.keys.quantize";
        if step_quantize {
            runner.rebuild_menu();
            runner.edit_menu_key(quantize, 1).unwrap();
        }
        runner.transport.transport = RuntimeTransportState::Playing;
        internal_pulses(&mut runner, step);
        finger(&mut runner, 2, true);
        internal_pulses(&mut runner, step);
        assert_eq!(runner.held_keys.held(0).len(), 1, "{what}");
        runner.rebuild_menu();
        runner.edit_menu_key("layers.0.link.pitch.mode", 1).unwrap();
        internal_pulses(&mut runner, step);
        finger(&mut runner, 2, false);
        internal_pulses(&mut runner, step);
        runner
            .edit_menu_key("layers.0.link.pitch.mode", -1)
            .unwrap();
        if step_quantize {
            runner.edit_menu_key(quantize, -1).unwrap();
        }
        internal_pulses(&mut runner, step);
        assert_silent_press_leaves_the_held_tile(&mut runner, &what);
    }
}

/// A scan plays a held tile's note at every lap and ends it with an Off of the next dark tile, so
/// the tile let go has no note left, whatever the lanes and event rows.
#[test]
fn a_silent_press_of_a_tile_let_go_after_a_scan_ends_no_other_tiles_note() {
    let (on, off, none) = (
        TriggerAction::NoteOn,
        TriggerAction::NoteOff,
        TriggerAction::None,
    );
    for lanes in [ScanLanes::Poly, ScanLanes::Mono] {
        for actions in [[on, none, off], [on, on, off], [on, none, none]] {
            for held_through in [true, false] {
                let what = format!("{lanes:?} {actions:?} held {held_through}");
                let mut runner = keys_layers(true);
                runner.layers[0].link.x.pitch_steps = 0;
                runner.layers[0].link.scan_lanes = lanes;
                set_actions(&mut runner, 0, actions);
                scan_layer(&mut runner, 0);
                runner.transport.transport = RuntimeTransportState::Playing;
                let lap = 8 * runner.step_pulses_for_layer(0);
                finger(&mut runner, 2, true);
                internal_pulses(&mut runner, 2 * lap);
                if !held_through {
                    // Let go and tapped again.
                    finger(&mut runner, 2, false);
                    finger(&mut runner, 2, true);
                }
                finger(&mut runner, 2, false);
                assert_silent_press_leaves_the_held_tile(&mut runner, &what);
            }
        }
    }
}

/// Turning a layer's scan off drains it, so no tile has a note left.
#[test]
fn a_silent_press_after_the_scan_is_turned_off_ends_no_other_tiles_note() {
    let mut runner = keys_layers(true);
    runner.layers[0].link.x.pitch_steps = 0;
    scan_layer(&mut runner, 0);
    runner.transport.transport = RuntimeTransportState::Playing;
    let step = runner.step_pulses_for_layer(0);
    finger(&mut runner, 2, true);
    play_steps(&mut runner, 8);
    finger(&mut runner, 2, false);
    runner.rebuild_menu();
    runner.edit_menu_key("layers.0.link.scanMode", -1).unwrap();
    internal_pulses(&mut runner, step);
    assert_silent_press_leaves_the_held_tile(&mut runner, "scan off");
}

/// A drain ends the note a scan left sounding on a tile, so the scan crossing the tile at
/// intensity 0 later ends no finger's note of its pitch.
#[test]
fn a_scan_crossing_a_drained_tile_at_intensity_0_ends_no_other_tiles_note() {
    let mut runner = keys_layers(true);
    runner.layers[0].link.x.pitch_steps = 0;
    set_actions(
        &mut runner,
        0,
        [
            TriggerAction::NoteOn,
            TriggerAction::None,
            TriggerAction::None,
        ],
    );
    scan_layer(&mut runner, 0);
    runner.transport.transport = RuntimeTransportState::Playing;
    finger(&mut runner, 2, true);
    play_steps(&mut runner, 8);
    runner.rebuild_menu();
    let stable = "layers.0.link.mapping.stable.action";
    runner.edit_menu_key(stable, 1).unwrap();
    runner.edit_menu_key(stable, -1).unwrap();
    runner.messages_without_snapshot().unwrap();
    assert!(runner.held_keys.held(0).is_empty());
    let held = finger(&mut runner, 7, true);
    let Some(&MusicalEvent::NoteOn { note, .. }) = held.last() else {
        panic!("the finger plays nothing: {held:?}");
    };
    silence(&mut runner);
    // The bar passes tile 2 but not yet tile 7.
    play_steps(&mut runner, 4);
    assert!(runner.held_keys.held(0).contains(&note));
}

/// A tap plays the Tile On instrument, so it ends no note a scan plays on the Stays On
/// instrument, and the bar crossing its tile at intensity 0 later still does.
#[test]
fn a_tap_leaves_the_note_of_the_stays_on_instrument_to_the_scan() {
    let mut runner = keys_layers(true);
    set_actions(
        &mut runner,
        0,
        [
            TriggerAction::NoteOn,
            TriggerAction::NoteOn,
            TriggerAction::None,
        ],
    );
    scan_layer(&mut runner, 0);
    runner.layers[0].link.activate.slot = 3;
    runner.refresh_all_layer_links();
    runner.transport.transport = RuntimeTransportState::Playing;
    // The bar strikes tile 1, and tile 2 stays on after it.
    finger(&mut runner, 1, true);
    finger(&mut runner, 2, true);
    play_steps(&mut runner, 8);
    assert_eq!(runner.held_keys.held(0).len(), 1);
    finger(&mut runner, 2, false);
    assert_eq!(runner.held_keys.held(0).len(), 1, "the tap's release");
    silence(&mut runner);
    finger(&mut runner, 2, true);
    assert_eq!(runner.held_keys.held(0).len(), 1, "the silent tap");
    play_steps(&mut runner, 8);
    assert!(runner.held_keys.held(0).is_empty(), "the scan's own end");
}
