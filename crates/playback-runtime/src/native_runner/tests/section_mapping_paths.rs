//! Mapping at Repeat on the paths beside the scan itself: Notes In keys, an overdubbing Looper,
//! Stop, a patch load, tile edits while a later section's note sounds, and every section count.

use super::midi_note_in::{keyboard_runner, press_play, recorded_events, send_note, tile_notes};
use super::patch_load_silence::same_patch;
use super::scan_events::{scan_runner, set_actions, step};
use super::sequencer_levels::{press, release, set_low_med_high};
use super::*;
use crate::native_runner::midi_drum::NativeMidiDrumPad;
use crate::native_runner::NoteMode;

const ON_OFF: [TriggerAction; 3] = [
    TriggerAction::NoteOn,
    TriggerAction::None,
    TriggerAction::NoteOff,
];

fn index((x, y): (usize, usize)) -> usize {
    y * GRID_WIDTH + x
}

/// Scans layer 0 along `axis` in `sections` that repeat the first one's mapping.
fn repeat_sections(runner: &mut NativeRunner, axis: ScanAxis, sections: u8) {
    let link = &mut runner.layers[0].link;
    link.scan_mode = ScanMode::Scanning;
    link.scan_axis = axis;
    link.scan_sections = sections;
    link.scan_mapping = ScanMapping::Repeat;
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
}

/// What `count` clock pulses play, sent one by one as the clock does.
fn pulses(runner: &mut NativeRunner, count: u32) -> Vec<RunnerMessage> {
    let each = (0..count).flat_map(|_| internal_pulses(runner, 1));
    each.collect()
}

/// A Looper on L1 overdubbing a row scan in two repeated sections, playing.
fn repeating_looper() -> NativeRunner {
    let mut runner = keyboard_runner("looper");
    repeat_sections(&mut runner, ScanAxis::Rows, 2);
    press_play(&mut runner);
    runner
}

fn recorded_tiles(runner: &NativeRunner) -> Vec<Value> {
    let events = recorded_events(runner, 0);
    events.iter().map(|event| event["tile"].clone()).collect()
}

/// Puts each tile on L1's `kind` slot under one voice, tuned to its column, and returns the key
/// that plays it.
fn assign_one_voice(
    runner: &mut NativeRunner,
    kind: InstrumentType,
    tiles: &[(usize, usize)],
) -> u8 {
    let slot = &mut runner.instruments[0];
    slot.kind = kind;
    slot.midi_enabled = true;
    slot.midi_drum.settings.enabled = true;
    let pads = tiles.iter().map(|&(x, y)| NativePadAssignment {
        pad: Pad::of_tile(x, y),
        voice: 1,
        level: None,
        tune_semis: x as i8,
        tune_cents: 0,
    });
    slot.sample_assignments = pads.clone().collect();
    Arc::make_mut(&mut slot.drum_pads).assignments = pads.collect();
    let notes = tiles.iter().map(|&(x, y)| NativeMidiDrumPad {
        pad: Pad::of_tile(x, y),
        note: 41,
        velocity: 90,
    });
    slot.midi_drum.assignments = notes.collect();
    match kind {
        InstrumentType::Drum => drum_config::drum_voice_midi_note(&slot.drum_config, 1),
        InstrumentType::Sampler => realtime_engine::synth::SAMPLER_FIRST_NOTE + 1,
        _ => 41,
    }
}

/// The lowest pad, on (5, 1), repeats a tile of the first section, so a key plays (1, 3): its
/// Tune, its Retrig, and the tile the Looper records. An Arp turn strikes that pad again.
#[test]
fn a_notes_in_pad_key_plays_the_lowest_tile_that_plays_its_own_pad() {
    for kind in [
        InstrumentType::Drum,
        InstrumentType::Sampler,
        InstrumentType::MidiDrum,
    ] {
        for arp in [false, true] {
            let mut runner = repeating_looper();
            let key = assign_one_voice(&mut runner, kind, &[(5, 1), (1, 3)]);
            let link = &mut runner.layers[0].link;
            if arp {
                link.arp.mode = ArpMode::Up;
                link.arp.speed = ArpSpeed::from_wire_name("1/32").unwrap();
            } else {
                link.set_stamp(1, "0", 3);
                link.paint_tile(1, 3, 1);
            }
            let mut messages = send_note(&mut runner, [0x90, key, 100]);
            assert_eq!(recorded_tiles(&runner), [index((1, 3))], "{kind:?}");
            messages.extend(pulses(&mut runner, 5));
            if kind == InstrumentType::MidiDrum {
                let events = routed_events(&messages, true).into_iter();
                let ons = events.filter(|event| matches!(event, MusicalEvent::NoteOn { .. }));
                assert!(ons.count() > 1, "{messages:?}");
                continue;
            }
            let hits = pad_hits(&messages);
            assert!(hits.len() > 1, "{kind:?} arp {arp}: {hits:?}");
            for hit in hits {
                let played = (hit.pad, hit.pitch_cents);
                assert_eq!(played, (25, 100), "{kind:?} arp {arp}");
            }
        }
    }
}

/// With its voice only on a later section's tile the key still sounds as that pad, but no tile
/// plays it, so the Looper records none.
#[test]
fn a_notes_in_pad_key_no_tile_plays_sounds_and_is_not_recorded() {
    for kind in [InstrumentType::Drum, InstrumentType::Sampler] {
        let mut runner = repeating_looper();
        let key = assign_one_voice(&mut runner, kind, &[(5, 1)]);
        let hits = pad_hits(&send_note(&mut runner, [0x90, key, 100]));
        assert_eq!(hits.len(), 1, "{kind:?}");
        assert_eq!((hits[0].pad, hits[0].pitch_cents), (13, 500), "{kind:?}");
        assert!(recorded_events(&runner, 0).is_empty(), "{kind:?}");
    }
}

/// The pad a key found may move while the key is down, to the other tile at Continue or off the
/// restamped one: the key-up still ends its note and the tile the Looper records.
#[test]
fn a_notes_in_pad_key_lets_go_after_its_tile_was_remapped() {
    for (kind, assign) in [
        (InstrumentType::Drum, "drum.assign.0.0"),
        (InstrumentType::Sampler, "sample.assign.0.0"),
        (InstrumentType::MidiDrum, "midiDrum.assign.0"),
    ] {
        for restamp in [false, true] {
            let case = format!("{kind:?} restamp {restamp}");
            let mut runner = repeating_looper();
            let key = assign_one_voice(&mut runner, kind, &[(5, 1), (1, 3)]);
            runner.layers[0].link.change_at = ChangeAt::Step;
            runner.rebuild_menu();
            let held = runner.held_keys.held_count();
            let down = send_note(&mut runner, [0x90, key, 100]);
            if kind == InstrumentType::Drum {
                assert_eq!(pad_hits(&down).len(), 1, "{case}");
            } else {
                assert_eq!(runner.held_keys.held_count(), held + 1, "{case}");
            }
            if restamp {
                assert!(runner.menu.focus_item_key(assign), "{case}");
                device_input(
                    &mut runner,
                    json!({ "type": "encoder_press", "id": "main" }),
                );
                assert!(runner.grid_assign.is_some(), "{case}");
                grid_tap(&mut runner, 1, 3);
                device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));
            } else {
                runner
                    .edit_menu_key("layers.0.link.scanMapping", -1)
                    .unwrap();
                assert_eq!(runner.layers[0].link.scan_mapping, ScanMapping::Continue);
            }
            send_note(&mut runner, [0x80, key, 0]);
            assert_eq!(runner.held_keys.held_count(), 0, "{case}");
            let events = recorded_events(&runner, 0);
            let tiles = events.iter().map(|event| event["tile"].as_u64().unwrap());
            assert_eq!(tiles.collect::<Vec<_>>(), [25, 25], "{case}: {events:?}");
            let kinds = events.iter().map(|event| event["kind"].clone());
            assert_eq!(
                kinds.collect::<Vec<_>>(),
                ["press", "release"],
                "{case}: {events:?}"
            );
            pulses(&mut runner, 16 * 6);
            runner.send(HostMessage::TransportStop).unwrap();
            assert_eq!(runner.held_keys.held_count(), 0, "{case}");
        }
    }
}

/// A pitched key and a stamped one record the tile whose own mapping plays the note, never a
/// later section's.
#[test]
fn an_overdubbing_looper_records_pitched_and_stamped_keys_in_the_first_section() {
    let notes = tile_notes();
    let note = notes[index((1, 3))];
    let mut runner = repeating_looper();
    send_note(&mut runner, [0x90, note, 100]);
    let recorded = recorded_tiles(&runner);
    let [tile] = &recorded[..] else {
        panic!("{recorded:?}")
    };
    let tile = tile.as_u64().unwrap() as usize;
    assert!(tile % GRID_WIDTH < 4, "{tile}");
    assert_eq!(notes[tile], note);

    let mut runner = repeating_looper();
    let stamps = &mut runner.layers[0].link.note_stamps;
    stamps.mode = NoteMode::Stamp;
    stamps.tiles[index((5, 1))] = Some(50);
    stamps.tiles[index((1, 3))] = Some(50);
    runner.refresh_active_mapping_config();
    send_note(&mut runner, [0x90, 50, 100]);
    assert_eq!(recorded_tiles(&runner), [index((1, 3))]);
}

/// Matching tiles at different Sequencer levels: each plays the first section's note at its own
/// level, on the scan and pressed by hand.
#[test]
fn a_repeated_tile_keeps_its_own_intensity() {
    let (first, second) = ((2, 1), (2, 5));
    let mut runner = scan_runner("hold", &[]);
    runner.transport.transport = RuntimeTransportState::Stopped;
    repeat_sections(&mut runner, ScanAxis::Columns, 2);
    runner.rebuild_menu();
    set_low_med_high(&mut runner);
    for (tile, turns) in [(first, -1), (second, 1)] {
        press(&mut runner, tile);
        turn_main(&mut runner, turns);
        release(&mut runner, tile);
    }
    runner.transport.transport = RuntimeTransportState::Playing;
    let messages = pulses(&mut runner, 16 * 6);
    let events = routed_events(&messages, false).into_iter();
    let played = events
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { note, velocity, .. } => Some((note, velocity)),
            _ => None,
        })
        .collect::<Vec<_>>();
    let [(low, 64), (high, 127)] = played[..] else {
        panic!("{played:?}")
    };
    assert_eq!(low, high, "the first section's note");

    runner.send(HostMessage::TransportStop).unwrap();
    runner.layers[0].link.note_preview = true;
    runner.refresh_active_interpretation_profile();
    assert_eq!(press(&mut runner, second), [127]);
}

#[test]
fn every_section_of_a_scan_plays_the_first_ones_note_either_way_round() {
    for axis in ScanAxis::ALL {
        for direction in ScanDirection::ALL {
            for sections in [2, 4, 8] {
                let count = usize::from(sections);
                let (mut notes, mut starts) = (Vec::new(), Vec::new());
                for section in 0..count {
                    let place = section * GRID_WIDTH / count;
                    let (x, y) = match axis {
                        ScanAxis::Columns => (2, place),
                        ScanAxis::Rows => (place, 2),
                    };
                    let case = format!("{axis:?} {direction:?} {sections} ({x}, {y})");
                    let mut runner = scan_runner("hold", &[]);
                    let link = &mut runner.layers[0].link;
                    link.scan_direction = direction;
                    link.scan_lanes = ScanLanes::Mono;
                    (link.x.pitch_steps, link.y.pitch_steps) = (2, 3);
                    repeat_sections(&mut runner, axis, sections);
                    set_actions(&mut runner, 0, ON_OFF);
                    grid_tap(&mut runner, x, y);
                    let steps = (0..=2 * count * GRID_WIDTH)
                        .map(|_| step(&mut runner))
                        .collect::<Vec<_>>();
                    let start = steps.iter().position(|played| !played.is_empty());
                    let start = start.unwrap_or_else(|| panic!("{case}: silent"));
                    let on = steps[start].join(" ");
                    assert_eq!(steps[start + 1], [on.replace('+', "-")], "{case}");
                    notes.push(on);
                    starts.push(start);
                }
                notes.dedup();
                assert_eq!(
                    notes.len(),
                    1,
                    "{axis:?} {direction:?} {sections}: {notes:?}"
                );
                starts.sort_unstable();
                starts.dedup();
                assert_eq!(starts.len(), count, "{axis:?} {direction:?} {sections}");
            }
        }
    }
}

/// A later section's note sounding on `kind`, through the stamp or the pad of (2, 1).
fn sounding(kind: InstrumentType, stamped: bool) -> NativeRunner {
    let mut runner = scan_runner("hold", &[]);
    runner.test_set_midi_enabled(true);
    assign_one_voice(&mut runner, kind, &[(2, 1), (3, 1)]);
    if stamped {
        let stamps = &mut runner.layers[0].link.note_stamps;
        stamps.mode = NoteMode::Stamp;
        stamps.selected = 55;
        stamps.tiles[index((2, 1))] = Some(50);
        stamps.tiles[index((3, 1))] = Some(50);
    }
    repeat_sections(&mut runner, ScanAxis::Columns, 2);
    set_actions(&mut runner, 0, ON_OFF);
    runner.rebuild_menu();
    grid_tap(&mut runner, 2, 5);
    pulses(&mut runner, 11 * 6 + 1);
    // A Drum is never held; its hit rings out unless something cuts it.
    let held = usize::from(kind != InstrumentType::Drum);
    assert_eq!(runner.held_keys.held_count(), held, "{kind:?} {stamped}");
    runner
}

/// The slots a repeated note sounds on here, and whether a stamp picks its note.
const SOUNDING: [(InstrumentType, bool); 5] = [
    (InstrumentType::Synth, false),
    (InstrumentType::Synth, true),
    (InstrumentType::Midi, true),
    (InstrumentType::Drum, false),
    (InstrumentType::Sampler, false),
];

#[test]
fn stop_and_a_patch_load_end_a_repeated_note() {
    for (kind, stamped) in SOUNDING {
        let mut runner = sounding(kind, stamped);
        runner.send(HostMessage::TransportStop).unwrap();
        assert_eq!(runner.held_keys.held_count(), 0, "{kind:?} {stamped}");

        let mut runner = sounding(kind, stamped);
        let result = RuntimeStoreResult::LoadPresetResult {
            name: "Same".into(),
            payload: Some(same_patch(&runner)),
        };
        runner.send(HostMessage::RuntimeResult { result }).unwrap();
        assert_eq!(runner.layers[0].link.scan_mapping, ScanMapping::Repeat);
        assert_eq!(runner.held_keys.held_count(), 0, "{kind:?} {stamped}");
    }
}

/// Assign repaints the first-section tile a sounding later one plays with: its note ends by the
/// scan's Off at the latest, and the next lap plays the new mapping.
#[test]
fn editing_the_first_sections_tile_while_a_repeated_note_sounds_leaves_none_hanging() {
    for (kind, stamped) in SOUNDING {
        let assign = match kind {
            _ if stamped => "layers.0.link.pitch.assign",
            InstrumentType::Drum => "drum.assign.0.0",
            InstrumentType::Sampler => "sample.assign.0.0",
            _ => continue,
        };
        let mut runner = sounding(kind, stamped);
        assert!(runner.menu.focus_item_key(assign), "{assign}");
        device_input(
            &mut runner,
            json!({ "type": "encoder_press", "id": "main" }),
        );
        assert!(runner.grid_assign.is_some(), "{assign}");
        grid_tap(&mut runner, 2, 1);
        pulses(&mut runner, 2 * 6);
        assert_eq!(runner.held_keys.held_count(), 0, "{kind:?} {stamped}");
        let lap = pulses(&mut runner, 16 * 6);
        let played = match stamped {
            true => routed_events(&lap, kind == InstrumentType::Midi)
                .iter()
                .filter_map(|event| match event {
                    MusicalEvent::NoteOn { note, .. } => Some(*note),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            false => pad_hits(&lap).iter().map(|hit| hit.voice).collect(),
        };
        assert_eq!(played, [if stamped { 55 } else { 0 }], "{kind:?}");
    }
}
