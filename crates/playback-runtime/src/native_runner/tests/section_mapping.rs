//! Link > Scanning > Mapping: with Repeat a scan plays a tile of a later section exactly as its
//! matching tile in the first section, whatever the Link has on either of them; with Continue
//! every tile plays its own mapping.

use super::scan_events::scan_runner;
use super::tempo_modulation::map_cc;
use super::*;
use crate::native_runner::midi_drum::NativeMidiDrumPad;
use crate::native_runner::NoteMode;
use crate::MidiControlChange;

const SECTIONS: usize = 2;
const STEP: u32 = 6;
/// A section's steps in pulses: eight 1/16 steps.
const SECTION: u32 = 8 * STEP;

#[derive(Clone, Copy, Debug)]
struct Case {
    axis: ScanAxis,
    kind: InstrumentType,
    stamped: bool,
    lanes: ScanLanes,
    arp: bool,
}

/// The first-section tile and its matching one in the second section.
fn tiles(axis: ScanAxis) -> [(usize, usize); 2] {
    match axis {
        ScanAxis::Columns => [(2, 1), (2, 5)],
        ScanAxis::Rows => [(1, 2), (5, 2)],
    }
}

/// The dark tiles the line reaches after each, where its Off falls.
fn after((x, y): (usize, usize), axis: ScanAxis) -> (usize, usize) {
    match axis {
        ScanAxis::Columns => (x + 1, y),
        ScanAxis::Rows => (x, y + 1),
    }
}

fn index((x, y): (usize, usize)) -> usize {
    y * GRID_WIDTH + x
}

/// A two-section scan whose first-section tile and its Off tile carry their own of every per-tile
/// Link property, and whose matching second-section tiles carry others.
fn runner(case: Case, mapping: ScanMapping, lit: (usize, usize)) -> NativeRunner {
    let mut runner = scan_runner("hold", &[]);
    runner.test_set_midi_enabled(true);
    let [first, second] = tiles(case.axis);
    let pad = |(x, y), voice| NativePadAssignment {
        pad: Pad::of_tile(x, y),
        voice,
        level: None,
        tune_semis: voice as i8,
        tune_cents: 0,
    };
    let instrument = &mut runner.instruments[0];
    instrument.kind = case.kind;
    instrument.midi_enabled = true;
    instrument.midi_channel = 3;
    let places = [
        first,
        after(first, case.axis),
        second,
        after(second, case.axis),
    ];
    let pads = [3, 3, 6, 6].into_iter().zip(places);
    instrument.sample_assignments = pads.clone().map(|(voice, at)| pad(at, voice)).collect();
    std::sync::Arc::make_mut(&mut instrument.drum_pads).assignments =
        pads.clone().map(|(voice, at)| pad(at, voice)).collect();
    instrument.midi_drum.settings.enabled = true;
    instrument.midi_drum.assignments = pads
        .map(|(voice, (x, y))| NativeMidiDrumPad {
            pad: Pad::of_tile(x, y),
            note: 40 + voice as u8,
            velocity: 90,
        })
        .collect();
    let layer = &mut runner.layers[0];
    layer.trigger_probability_map[index(second)] = TileProbability::Zero;
    layer.param_mods.x[0] = Some(numeric_binding("instruments.0.mixer.volume", 0.0, 127.0));
    layer.param_mods.y[0] = Some(numeric_binding("instruments.0.mixer.pan", 0.0, 32.0));
    let link = &mut layer.link;
    link.trigger_probability_mode = TriggerProbabilityMode::Custom;
    link.always_note_off = true;
    link.scan_axis = case.axis;
    link.scan_sections = SECTIONS as u8;
    link.scan_mapping = mapping;
    link.scan_lanes = case.lanes;
    link.x.pitch_steps = 2;
    link.y.pitch_steps = 3;
    for axis in [&mut link.x, &mut link.y] {
        for lane in [
            &mut axis.velocity,
            &mut axis.filter_cutoff,
            &mut axis.filter_resonance,
            &mut axis.bend,
        ] {
            lane.enabled = true;
            lane.grid_offset = 1;
        }
    }
    link.set_stamp(1, "1/2", 1);
    link.set_stamp(2, "1/4", 2);
    link.paint_tile(first.0, first.1, 1);
    link.paint_tile(second.0, second.1, 2);
    if case.stamped {
        link.note_stamps.mode = NoteMode::Stamp;
        for (note, at) in [50, 50, 70, 70].into_iter().zip(places) {
            link.note_stamps.tiles[index(at)] = Some(note);
        }
    }
    if case.arp {
        link.arp.mode = ArpMode::Up;
        link.arp.speed = ArpSpeed::from_wire_name("1/32").unwrap();
    }
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    grid_tap(&mut runner, lit.0, lit.1);
    runner
}

/// Everything `pulses` clock pulses play, as text with the pulse it plays on.
fn played(runner: &mut NativeRunner, pulses: u32) -> Vec<(u32, String)> {
    (0..pulses)
        .flat_map(|pulse| {
            let messages = internal_pulses(runner, 1);
            let notes = [false, true].map(|midi| format!("{:?}", routed_events(&messages, midi)));
            let pads = format!("{:?}", pad_events(&messages));
            notes
                .into_iter()
                .chain([pads])
                .filter(|text| text != "[]")
                .map(move |text| (pulse, text))
        })
        .collect()
}

fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for axis in ScanAxis::ALL {
        for kind in [
            InstrumentType::Synth,
            InstrumentType::Sampler,
            InstrumentType::Drum,
            InstrumentType::Midi,
            InstrumentType::MidiDrum,
        ] {
            for stamped in [false, true] {
                for lanes in ScanLanes::ALL {
                    for arp in [false, true] {
                        cases.push(Case {
                            axis,
                            kind,
                            stamped,
                            lanes,
                            arp,
                        });
                    }
                }
            }
        }
    }
    cases
}

#[test]
fn a_repeated_section_plays_every_tile_as_its_match_in_the_first_one() {
    for case in cases() {
        let [first, second] = tiles(case.axis);
        let own = played(&mut runner(case, ScanMapping::Repeat, first), SECTION);
        assert!(!own.is_empty(), "{case:?}");
        let mut repeated = runner(case, ScanMapping::Repeat, second);
        assert_eq!(played(&mut repeated, SECTION), [], "{case:?}");
        assert_eq!(played(&mut repeated, SECTION), own, "{case:?}");
        let modulated = |runner: &NativeRunner| {
            let mixer = &runner.instruments[0];
            (mixer.volume, mixer.pan_pos)
        };
        let mut reference = runner(case, ScanMapping::Repeat, first);
        played(&mut reference, SECTION);
        assert_eq!(modulated(&repeated), modulated(&reference), "{case:?}");
        let lit = repeated.active_engine().model().unwrap().tiles;
        assert!(lit[index(second)] && !lit[index(first)], "{case:?}");
    }
}

/// Continue leaves a later section its own mapping: here a tile whose Trigger Prob. is zero, which
/// plays nothing, and with it full its own pad, stamp and pitch.
#[test]
fn a_continued_section_plays_its_own_mapping() {
    for case in cases().into_iter().filter(|case| !case.arp) {
        let [first, second] = tiles(case.axis);
        let first = played(&mut runner(case, ScanMapping::Continue, first), SECTION);
        let mut own = runner(case, ScanMapping::Continue, second);
        let silent = played(&mut own, 2 * SECTION);
        assert!(
            silent
                .iter()
                .all(|(_, text)| !text.contains("NoteOn") && !text.contains("Hit")),
            "{case:?}: {silent:?}"
        );
        let mut own = runner(case, ScanMapping::Continue, second);
        own.layers[0].trigger_probability_map[index(second)] = TileProbability::Full;
        played(&mut own, SECTION);
        let own = played(&mut own, SECTION);
        assert!(!own.is_empty(), "{case:?}");
        assert_ne!(own, first, "{case:?}");
    }
}

/// A finger on a later section's tile plays the first section's note and pad under Repeat, and
/// letting go ends it, also with another finger on the matching tile or a second press meanwhile.
#[test]
fn a_live_press_in_a_repeated_section_plays_its_match_and_ends_at_its_finger_up() {
    for case in cases() {
        let [first, second] = tiles(case.axis);
        let start = || {
            let mut runner = runner(case, ScanMapping::Repeat, (7, 7));
            runner.transport.transport = RuntimeTransportState::Stopped;
            runner.layers[0].link.note_preview = true;
            runner.refresh_active_interpretation_profile();
            runner
        };
        let touch = |runner: &mut NativeRunner, kind: &str, (x, y): (usize, usize)| {
            let messages = device_input(runner, json!({ "type": kind, "x": x, "y": y }));
            let mut heard = format!("{:?}", pad_events(&messages));
            for midi in [false, true] {
                heard += &format!("{:?}", routed_events(&messages, midi));
            }
            heard
        };
        let (mut one, mut other) = (start(), start());
        for kind in ["grid_press", "grid_release"] {
            let own = touch(&mut one, kind, first);
            assert_eq!(touch(&mut other, kind, second), own, "{case:?} {kind}");
        }
        assert_eq!(other.held_keys.held_count(), 0, "{case:?}");
        assert!(other.live_keys.is_empty(), "{case:?}");

        for [press, meanwhile] in [[first, second], [second, first]] {
            let mut both = start();
            touch(&mut both, "grid_press", press);
            touch(&mut both, "grid_press", meanwhile);
            touch(&mut both, "grid_release", press);
            assert_eq!(both.live_keys.len(), 1, "{case:?}");
            touch(&mut both, "grid_release", meanwhile);
            assert!(both.live_keys.is_empty(), "{case:?}");
            assert_eq!(both.held_keys.held_count(), 0, "{case:?}");
        }
    }
}

/// Mapping, Sections and Scan Axis turned in the menu while a later section's note and a finger's
/// sound: every note ends, the scan's at the layer's next step at the latest.
#[test]
fn a_note_ends_when_mapping_sections_or_axis_change_while_it_sounds() {
    for case in cases() {
        for (key, delta) in [
            ("scanMapping", -1),
            ("scanSections", 1),
            ("scanSections", -1),
            ("scanAxis", if case.axis == ScanAxis::Rows { 1 } else { -1 }),
        ] {
            let [_, second] = tiles(case.axis);
            let mut runner = runner(case, ScanMapping::Repeat, second);
            runner.layers[0].link.note_preview = true;
            runner.rebuild_menu();
            played(&mut runner, SECTION + 3 * STEP + 4);
            if case.kind == InstrumentType::Synth && !case.arp {
                assert_ne!(runner.held_keys.held_count(), 0, "{case:?}: nothing sounds");
            }
            let (x, y) = (7, 7);
            device_input(&mut runner, json!({ "type": "grid_press", "x": x, "y": y }));
            let key = format!("layers.0.link.{key}");
            runner.edit_menu_key(&key, delta).unwrap();
            device_input(
                &mut runner,
                json!({ "type": "grid_release", "x": x, "y": y }),
            );
            // A dark grid plays nothing new.
            for (x, y) in [second, (7, 7)] {
                if runner.layers[0].engine.model().unwrap().tiles[index((x, y))] {
                    runner.layers[0].link.note_preview = false;
                    runner.refresh_active_interpretation_profile();
                    grid_tap(&mut runner, x, y);
                }
            }
            played(&mut runner, 3 * STEP);
            assert_eq!(
                runner.held_keys.held_count(),
                0,
                "{case:?} {key} {delta}: a note hangs"
            );
        }
    }
}

/// A CC on Mapping turns it while the scan plays: the held note ends at the next step, and a CC
/// that changes nothing, as with one section, ends none.
#[test]
fn a_bound_mapping_ends_the_moved_notes_only_when_it_moves_them() {
    for (sections, ends) in [(2, true), (1, false)] {
        let mut runner = scan_runner("hold", &[]);
        runner.test_set_midi_enabled(true);
        let link = &mut runner.layers[0].link;
        link.scan_sections = sections;
        link.change_at = ChangeAt::Step;
        link.deactivate.action = TriggerAction::None;
        link.stable.action = TriggerAction::None;
        map_cc(&mut runner, 0, "layers.0.link.scanMapping");
        runner.refresh_active_mapping_config();
        runner.refresh_active_interpretation_profile();
        runner.rebuild_menu();
        grid_tap(&mut runner, 0, 2);
        runner.transport.transport = RuntimeTransportState::Playing;
        internal_pulses(&mut runner, STEP);
        assert_eq!(runner.held_keys.held_count(), 1);
        let cc = runner.midi_cc_mappings[0].cc;
        for value in [0, 127] {
            let change = MidiControlChange::parse(&[0xB0, cc, value]).unwrap();
            runner.send(change.into()).unwrap();
        }
        assert_eq!(runner.layers[0].link.scan_mapping, ScanMapping::Repeat);
        internal_pulses(&mut runner, STEP);
        assert_eq!(runner.held_keys.held_count() == 0, ends, "{sections}");
    }
}

/// An X slot reads the column the tile's mapping sits in.
#[test]
fn an_x_slot_reads_the_matching_tiles_column() {
    let case = Case {
        axis: ScanAxis::Rows,
        kind: InstrumentType::Synth,
        stamped: false,
        lanes: ScanLanes::Poly,
        arp: false,
    };
    let volume = |mapping, lit| {
        let mut runner = runner(case, mapping, lit);
        runner.layers[0].trigger_probability_map = [TileProbability::Full; 64];
        played(&mut runner, 2 * SECTION);
        runner.instruments[0].volume
    };
    let [first, second] = tiles(case.axis);
    let own = volume(ScanMapping::Repeat, first);
    assert_eq!(volume(ScanMapping::Repeat, second), own);
    assert_ne!(volume(ScanMapping::Continue, second), own);
}
