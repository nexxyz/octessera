//! Edits while keys are down: what does not drain the layer plays from the next turn, as an
//! arpeggiator's knobs do, and each turn strikes its key as its instrument plays the tile then.

use super::super::sampler_tiles::sampler_runner;
use super::*;
use crate::native_runner::midi_drum::NativeMidiDrumTile;

/// Each pitched note-on of the next `pulses` pulses, as (note, length).
fn struck(runner: &mut NativeRunner, pulses: u32) -> Vec<(u8, Option<u32>)> {
    routed_events(&pulse_by_pulse(runner, pulses), false)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn {
                note, duration_ms, ..
            } => Some((note, duration_ms)),
            _ => None,
        })
        .collect()
}

fn set_number(runner: &mut NativeRunner, key: &str, value: i32) {
    assert!(runner.menu.set_number_value_for_key(key, value), "{key}");
    runner.apply_or_schedule_menu_key(key).unwrap();
}

/// Under 2:1 swing a Synced 1/16 turn in a beat's first eighth lasts 8 pulses and one in its
/// second 4, so at a Gate of 100% each pitched turn lasts until the next: 166 or 83 ms at 120 BPM.
#[test]
fn a_turns_gate_follows_the_swung_length_of_its_turn() {
    let mut runner = arp_keys(ArpMode::Up, "1/16");
    runner.layers[0].link.arp.gate_pct = 100;
    (runner.transport.swing_a, runner.transport.swing_b) = (2, 1);
    pulse_by_pulse(&mut runner, 24);
    press(&mut runner, 2);
    let lengths: Vec<_> = struck(&mut runner, 48)
        .into_iter()
        .filter_map(|(_, length)| length)
        .collect();
    assert!(
        lengths.contains(&166) && lengths.contains(&83),
        "{lengths:?}"
    );
    assert!(
        lengths.iter().all(|length| [166, 83].contains(length)),
        "{lengths:?}"
    );
}

/// Octaves and Mode from the menu and Gate from a binding, each turned while a chord is held,
/// play from the next turn and leave the keys down; Octaves and Mode, which rank the notes
/// another way, forget where the note played last sorts.
#[test]
fn mode_octaves_and_gate_edits_play_from_the_next_turn() {
    let [a, b, ..] = row_notes();
    let mut runner = arp_keys(ArpMode::Up, "1/8");
    runner.rebuild_menu();
    press(&mut runner, 1);
    press(&mut runner, 2);
    let full = Some(200);
    let ranked = |runner: &NativeRunner| {
        runner.link_arp.pools[0]
            .iter()
            .any(|pool| pool.played.is_some())
    };
    assert_eq!(struck(&mut runner, 12), [(a, full)]);
    assert!(ranked(&runner));
    set_number(&mut runner, "layers.0.link.arp.octaveSpread", 1);
    assert!(!ranked(&runner), "an Octaves change");
    assert_eq!(struck(&mut runner, 12), [(b, full)]);
    assert!(ranked(&runner));
    runner.edit_menu_key("layers.0.link.arp.mode", 1).unwrap();
    assert_eq!(runner.layers[0].link.arp.mode, ArpMode::Down);
    assert!(!ranked(&runner), "a Mode change");
    // Down over b+12 a+12 b a from its third place, then a new pass.
    assert_eq!(struck(&mut runner, 24), [(b, full), (a, full)]);
    assert!(runner.apply_param_binding_value(
        "layers.0.link.arp.gatePct",
        json!(40),
        &mut Default::default()
    ));
    assert_eq!(struck(&mut runner, 12), [(b + 12, Some(100))]);
    assert_eq!(arp_pool_keys(&runner, 0).len(), 2);
}

/// Note Preview moves nothing of where the layer's notes go: the pool plays on.
#[test]
fn a_note_preview_edit_keeps_the_pool() {
    let mut runner = arp_keys(ArpMode::Up, "1/16");
    runner.rebuild_menu();
    press(&mut runner, 1);
    press(&mut runner, 2);
    turns(&mut runner, 13);
    runner
        .edit_menu_key("layers.0.link.notePreview", -1)
        .unwrap();
    assert_eq!(arp_pool_keys(&runner, 0).len(), 2);
    assert_eq!(times(&turns(&mut runner, 12)), [18.0, 24.0]);
}

/// A Scan Dir flip turns the line round where it is: the column under it stays the pool and goes
/// on arpeggiating inside its step.
#[test]
fn a_scan_dir_flip_keeps_the_scanned_column_in_the_pool() {
    let mut runner = super::super::scan_events::scan_runner("oneshot", &[]);
    for y in [1, 2, 4] {
        grid_tap(&mut runner, 1, y);
    }
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.speed = ArpSpeed::from_wire_name("1/64").unwrap();
    runner.rebuild_menu();
    let mut first = Vec::new();
    for _ in 0..48 {
        first = turns(&mut runner, 1);
        if !first.is_empty() {
            break;
        }
    }
    let [(at, _)] = first[..] else {
        panic!("the column's first turn: {first:?}")
    };
    runner
        .edit_menu_key("layers.0.link.scanDirection", 1)
        .unwrap();
    assert_eq!(arp_pool_keys(&runner, 0).len(), 3);
    assert_eq!(
        times(&turns(&mut runner, 5)),
        [at + 1.5, at + 3.0, at + 4.5]
    );
}

/// A Sampler on a Keys layer at step quantize through an Up Arp at one turn a step.
fn sampler_keys(note_behavior: &str) -> NativeRunner {
    let mut runner = sampler_runner(note_behavior);
    runner
        .replace_layer_engine_with_config(
            0,
            NativeBehavior::Keys,
            json!({ "quantize": "step" }),
            None,
        )
        .unwrap();
    runner.set_layer_step_rate_pulses(0, 12);
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.speed = ArpSpeed::from_wire_name("1/8").unwrap();
    runner.rebuild_menu();
    runner
}

fn tile_hits(runner: &mut NativeRunner, pulses: u32) -> Vec<crate::protocol::TileHit> {
    pulse_by_pulse(runner, pulses)
        .into_iter()
        .flat_map(|message| match message {
            RunnerMessage::TileHits { hits } => hits,
            _ => Vec::new(),
        })
        .collect()
}

/// A held Sampler tile restamped with another Tune plays it from its next turn.
#[test]
fn a_held_sampler_tiles_new_tune_plays_from_its_next_turn() {
    let mut runner = sampler_keys("hold");
    device_input(&mut runner, json!({ "type": "grid_press", "x": 1, "y": 0 }));
    let first = tile_hits(&mut runner, 12);
    set_number(&mut runner, "instruments.0.tile.tuneSemis", 7);
    runner.handle_sample_assignment_grid_press(0, 2, 1, 0);
    let next = tile_hits(&mut runner, 12);
    let strikes = |hits: &[crate::protocol::TileHit]| {
        hits.iter()
            .filter(|hit| hit.velocity > 0)
            .map(|hit| hit.pitch_cents)
            .collect::<Vec<_>>()
    };
    assert_eq!(strikes(&next), [strikes(&first)[0] + 600]);
}

/// Sampler tiles, looping pads included, pressed on one step and let go on the next leave
/// nothing ringing and no key held.
#[test]
fn sampler_tiles_let_go_leave_nothing_ringing() {
    for looping in [false, true] {
        let mut runner = sampler_keys("hold");
        for (pad, assignment) in runner.instruments[0]
            .sample_assignments
            .iter_mut()
            .enumerate()
        {
            assignment.sample_slot = pad;
        }
        if looping {
            let mut payload = runner.config_payload();
            for pad in 0..3 {
                payload["runtimeConfig"]["instruments"][0]["sample"]["slots"][pad]["loop"] =
                    json!("forward");
            }
            runner.apply_config_payload(payload).unwrap();
            runner.transport.transport = RuntimeTransportState::Playing;
        }
        for x in 1..=3 {
            device_input(&mut runner, json!({ "type": "grid_press", "x": x, "y": 0 }));
        }
        let mut hits = tile_hits(&mut runner, 12);
        for x in 1..=3 {
            device_input(
                &mut runner,
                json!({ "type": "grid_release", "x": x, "y": 0 }),
            );
        }
        hits.extend(tile_hits(&mut runner, 48));
        let ringing = (1..=3_u8)
            .map(|tile| {
                hits.iter()
                    .filter(|hit| hit.tile == tile)
                    .map(|hit| if hit.velocity > 0 { 1 } else { -1 })
                    .sum::<i32>()
            })
            .collect::<Vec<_>>();
        assert!(
            ringing.iter().all(|count| *count <= 0),
            "looping {looping}: {ringing:?} from {hits:?}"
        );
        assert_eq!(runner.held_keys.held_count(), 0, "looping {looping}");
        assert!(arp_pool_keys(&runner, 0).is_empty());
    }
}

/// A finger held on a Hold Sampler tile through the Arp, while another layer on the same
/// Sampler moves its pitches: that layer's drain at the step both share releases the Sampler and
/// forgets the finger's key, and the turn struck at that step is gone with it, so the finger-up
/// leaves nothing ringing.
#[test]
fn a_drain_at_a_shared_step_takes_the_turn_struck_there() {
    let mut runner = sampler_keys("hold");
    runner
        .replace_layer_engine_with_config(
            0,
            NativeBehavior::Keys,
            json!({ "quantize": "immediate" }),
            None,
        )
        .unwrap();
    runner
        .replace_layer_engine_with_config(1, NativeBehavior::Keys, json!({}), None)
        .unwrap();
    runner.set_layer_step_rate_pulses(1, 12);
    let link = &mut runner.layers[1].link;
    (
        link.activate.slot,
        link.stable.slot,
        link.deactivate.slot,
        link.live_slot,
    ) = (0, 0, 0, 0);
    pulse_by_pulse(&mut runner, 24);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 1, "y": 0 }));
    let mut hits = tile_hits(&mut runner, 6);
    let mut deltas = std::collections::BTreeMap::new();
    assert!(runner.apply_param_binding_value("layers.1.link.pitch.root", json!("F#"), &mut deltas));
    hits.extend(tile_hits(&mut runner, 12));
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 1, "y": 0 }),
    );
    hits.extend(tile_hits(&mut runner, 24));
    let ringing = hits
        .iter()
        .map(|hit| if hit.velocity > 0 { 1 } else { -1 })
        .sum::<i32>();
    assert!(ringing <= 0, "{hits:?}");
    assert_eq!(runner.held_keys.held_count(), 0, "{hits:?}");
}

/// A MIDI Inst. sending on a MIDI Drum's channel goes round as struck keys do, with no length
/// of its own, so its tile's release ends the turn still sounding: nothing is left held.
#[test]
fn a_midi_inst_on_a_midi_drums_channel_ends_its_turn_at_its_release() {
    let mut runner = arp_keys(ArpMode::Up, "1/8");
    runner.test_set_midi_enabled(true);
    let inst = &mut runner.instruments[0];
    inst.kind = InstrumentType::Midi;
    inst.note_behavior = NoteBehavior::Hold;
    inst.midi_enabled = true;
    inst.midi_channel = 10;
    let drum = &mut runner.instruments[1];
    drum.kind = InstrumentType::MidiDrum;
    drum.midi_drum.settings.enabled = true;
    drum.midi_drum.settings.channel = 10;
    runner.rebuild_menu();
    press(&mut runner, 1);
    let mut played = routed_events(&pulse_by_pulse(&mut runner, 36), true);
    release(&mut runner, 1);
    played.extend(routed_events(&pulse_by_pulse(&mut runner, 36), true));
    let (ons, offs) = played
        .iter()
        .fold((0, 0), |(ons, offs), event| match event {
            MusicalEvent::NoteOn { .. } => (ons + 1, offs),
            MusicalEvent::NoteOff { .. } => (ons, offs + 1),
            MusicalEvent::Cc { .. } => (ons, offs),
        });
    assert!(ons > 1 && ons == offs, "{played:?}");
    assert_eq!(runner.held_keys.held_count(), 0, "{played:?}");
}

/// A MIDI Drum held through the Arp: each turn plays the slot's Duration as it is then, Off
/// included, and a tile cleared meanwhile sits its turns out while it stays down.
#[test]
fn a_midi_drum_turn_plays_the_current_duration_and_a_cleared_tile_sits_out() {
    let mut runner = arp_keys(ArpMode::Up, "1/8");
    runner.test_set_midi_enabled(true);
    let (x, y) = TILES[1];
    let drum = &mut runner.instruments[0];
    drum.kind = InstrumentType::MidiDrum;
    drum.midi_drum.settings.enabled = true;
    drum.midi_drum.settings.channel = 10;
    drum.midi_drum.settings.gate.ms = 100;
    drum.midi_drum.assignments = vec![NativeMidiDrumTile {
        x,
        y,
        note: 38,
        velocity: 90,
    }];
    runner.rebuild_menu();
    let lengths = |runner: &mut NativeRunner| {
        routed_events(&pulse_by_pulse(runner, 12), true)
            .into_iter()
            .filter_map(|event| match event {
                MusicalEvent::NoteOn { duration_ms, .. } => Some(duration_ms),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    press(&mut runner, 2);
    let mut played = lengths(&mut runner);
    set_number(&mut runner, "instruments.0.midiDrum.gateMs", 300);
    played.extend(lengths(&mut runner));
    set_number(&mut runner, "instruments.0.midiDrum.gateMs", 0);
    played.extend(lengths(&mut runner));
    assert_eq!(played, [Some(100), Some(300), None]);
    runner.instruments[0].midi_drum.assignments.clear();
    assert!(
        lengths(&mut runner).is_empty(),
        "a cleared tile plays nothing"
    );
    assert_eq!(arp_pool_keys(&runner, 0).len(), 1, "its key is still down");
}
