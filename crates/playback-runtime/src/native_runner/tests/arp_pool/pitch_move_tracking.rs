//! A pitch move on an Arp layer keeps track of every key it moves: a mono lane's last note by its
//! own tile, a release still waiting by the key it named before the move, and a Retrig key whose
//! window closed by bringing it back, so nothing stays in the pool after its tile lets go.

use super::super::sampler_tiles::sampler_runner;
use super::super::scan_events::scan_layer;
use super::super::tempo_modulation::{set_menu_enum, set_menu_number};
use super::*;

fn tile_down(runner: &mut NativeRunner, (x, y): (usize, usize)) {
    device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }));
}

fn tile_up(runner: &mut NativeRunner, (x, y): (usize, usize)) {
    device_input(runner, json!({ "type": "grid_release", "x": x, "y": y }));
}

/// The note tile `x`, `y` plays on layer 0 now.
fn tile_pitch(runner: &NativeRunner, (x, y): (usize, usize)) -> u8 {
    let profile = runner.interpretation_profile_for_layer(0);
    let intent = platform_core::TileTriggerIntent {
        x,
        y,
        degree: platform_core::compute_degree(GRID_WIDTH, GRID_HEIGHT, x, y, &profile),
        kind: platform_core::TileTriggerKind::Activate,
        intensity: platform_core::DEFAULT_TILE_INTENSITY,
    };
    let mapping = runner.mapping_config_for_layer(0);
    match platform_core::map_intents_to_musical_events(&[intent], &mapping).events[..] {
        [MusicalEvent::NoteOn { note, .. }] => note,
        ref events => panic!("{events:?}"),
    }
}

/// Two Sampler tiles on different pads in one row of a row scan play one pitch under the scan's
/// X Steps of 0, until X Steps splits them: each mono lane's last note moves with its own tile's
/// key, so the line leaving them lets both go.
#[test]
fn collapsed_pitches_splitting_let_each_mono_lane_go_of_its_own_key() {
    let mut runner = sampler_runner("hold");
    runner
        .replace_layer_engine_with_config(0, NativeBehavior::Sequencer, Value::Null, None)
        .unwrap();
    runner.instruments[0].sample_assignments = [(1, 1), (2, 2)]
        .into_iter()
        .map(|(x, sample_slot)| NativePadAssignment {
            pad: Pad::of_tile(x, 0),
            voice: sample_slot,
            level: None,
            tune_semis: 0,
            tune_cents: 0,
        })
        .collect();
    scan_layer(&mut runner, 0);
    let link = &mut runner.layers[0].link;
    link.scan_axis = ScanAxis::Rows;
    link.scan_lanes = ScanLanes::Mono;
    link.arp.mode = ArpMode::Up;
    link.arp.speed = ArpSpeed::from_wire_name("1/16").unwrap();
    runner.rebuild_menu();
    runner.refresh_all_layer_links();
    grid_tap(&mut runner, 1, 0);
    grid_tap(&mut runner, 2, 0);
    for _ in 0..96 {
        if arp_pool_keys(&runner, 0).len() == 2 {
            break;
        }
        internal_pulses(&mut runner, 1);
    }
    let [(0, a), (0, b)] = arp_pool_keys(&runner, 0)[..] else {
        panic!("both tiles in the pool: {:?}", arp_pool_keys(&runner, 0));
    };
    assert_eq!(a, b, "one pitch on two pads");
    set_menu_number(&mut runner, "layers.0.link.pitch.xSteps", 2);
    let step = runner.step_pulses_for_layer(0);
    internal_pulses(&mut runner, step);
    assert_eq!(arp_pool_keys(&runner, 0), []);
}

/// Tile A's Off waits for its Delay Stamp at A's pitch when a Root move takes tile B to that
/// pitch: a press before the Off lands lets A go and keeps B arpeggiating at its new pitch.
#[test]
fn a_release_waiting_at_a_moved_keys_new_pitch_lets_only_its_own_key_go() {
    let tiles = (0..GRID_HEIGHT)
        .flat_map(|y| (0..GRID_WIDTH).map(move |x| (x, y)))
        .collect::<Vec<_>>();
    let mut runner = arp_keys(ArpMode::Up, "1/8");
    (runner.layers[0].link.scale, runner.layers[0].link.root) = ("major".into(), "C".into());
    let before = tiles
        .iter()
        .map(|tile| tile_pitch(&runner, *tile))
        .collect::<Vec<_>>();
    runner.layers[0].link.root = "D".into();
    let after = tiles
        .iter()
        .map(|tile| tile_pitch(&runner, *tile))
        .collect::<Vec<_>>();
    runner.layers[0].link.root = "C".into();
    runner.refresh_all_layer_links();
    let (a, b) = (0..tiles.len())
        .flat_map(|a| (0..tiles.len()).map(move |b| (a, b)))
        .find(|(a, b)| before[*a] == after[*b] && before[*b] != after[*b])
        .unwrap_or_else(|| panic!("{before:?} {after:?}"));
    let c = (0..tiles.len())
        .find(|c| ![before[a], before[b], after[b]].contains(&before[*c]))
        .unwrap();
    runner.layers[0].link.set_stamp(1, "1/2", 0);
    runner.layers[0].link.delay_stamp_tiles[a] = 1;
    runner.rebuild_menu();
    tile_down(&mut runner, tiles[a]);
    tile_down(&mut runner, tiles[b]);
    internal_pulses(&mut runner, 20);
    assert_eq!(arp_pool_keys(&runner, 0), [(0, before[b]), (0, before[a])]);
    tile_up(&mut runner, tiles[a]);
    internal_pulses(&mut runner, 5);
    set_menu_enum(&mut runner, "layers.0.link.pitch.root", "D");
    tile_down(&mut runner, tiles[c]);
    assert_eq!(arp_pool_keys(&runner, 0), [(0, after[b])]);
    tile_up(&mut runner, tiles[b]);
    tile_up(&mut runner, tiles[c]);
    internal_pulses(&mut runner, 48);
    assert_eq!(arp_pool_keys(&runner, 0), []);
}

/// A Retrig 1 tile at a Gate of 30% is out of the pool between its first hit's window and its
/// last hit when a Scale change and a press land: the press flushes its last hit, so its key
/// comes back at its new pitch and goes on arpeggiating until it lets go.
#[test]
fn a_retrig_key_between_its_windows_comes_back_at_its_new_pitch() {
    let mut runner = arp_keys(ArpMode::Up, "1/32");
    runner.layers[0].link.scale = "major".into();
    runner.layers[0].link.stamp_every_tile("0", 1);
    runner.refresh_all_layer_links();
    runner.layers[0].link.arp.gate_pct = 30;
    runner.rebuild_menu();
    press(&mut runner, 2);
    internal_pulses(&mut runner, 14);
    assert_eq!(arp_pool_keys(&runner, 0), [], "between its windows");
    set_menu_enum(&mut runner, "layers.0.link.pitch.scale", "minor_pentatonic");
    let moved = tile_pitch(&runner, (2, 2));
    press(&mut runner, 4);
    assert_eq!(arp_pool_keys(&runner, 0), [(0, moved)]);
    assert!(!turns(&mut runner, 9).is_empty());
    release(&mut runner, 2);
    release(&mut runner, 4);
    internal_pulses(&mut runner, 48);
    assert_eq!(arp_pool_keys(&runner, 0), []);
}

/// Under swing one clock pulse can bring an Arp turn and, just after it, the step a new Root comes in
/// at: the turn, still at the old pitch, ends there with every other key.
#[test]
fn a_turn_just_before_the_step_of_a_new_root_ends_with_it() {
    for (rate, speed) in [("1/32", "1/8"), ("1/16T", "1/8"), ("1/32T", "1/8T")] {
        for wait in 0..48 {
            let case = format!("Step Rate {rate}, Speed {speed}, pulse {wait}");
            let mut runner = sampler_runner("hold");
            runner
                .replace_layer_engine_with_config(0, NativeBehavior::Keys, Value::Null, None)
                .unwrap();
            runner.instruments[0].sample_assignments = vec![NativePadAssignment {
                pad: Pad::of_tile(2, 0),
                voice: 1,
                level: None,
                tune_semis: 0,
                tune_cents: 0,
            }];
            let link = &mut runner.layers[0].link;
            (link.scale, link.root) = ("major".into(), "C".into());
            link.arp.mode = ArpMode::Up;
            link.arp.timing = ArpTiming::Free;
            link.arp.speed = ArpSpeed::from_wire_name(speed).unwrap();
            runner.rebuild_menu();
            runner.refresh_all_layer_links();
            set_menu_number(&mut runner, "transport.swingA", 5);
            set_menu_number(&mut runner, "transport.swingB", 2);
            set_menu_enum(&mut runner, "algorithmStep", rate);
            runner.transport.transport = RuntimeTransportState::Stopped;
            super::super::midi_note_in::press_play(&mut runner);
            internal_pulses(&mut runner, 5 + wait % 7);
            tile_down(&mut runner, (2, 0));
            internal_pulses(&mut runner, 13 + wait);
            assert!(!runner.held_keys.held(0).is_empty(), "{case}");
            runner.layers[0].link.root = "D".into();
            runner.refresh_all_layer_links();
            internal_pulses(&mut runner, 5);
            tile_up(&mut runner, (2, 0));
            internal_pulses(&mut runner, 24);
            let left = runner.held_keys.held(0);
            assert!(left.is_empty(), "{case}: {left:?}");
        }
    }
}

/// The same turn of a tile whose Off still waits on its Delay, as after a new Step Rate brings the
/// next step before it: the new Root lets the key go before it moves the others, so its turn has to
/// end there too.
#[test]
fn a_turn_of_a_key_whose_off_waits_ends_with_a_new_root() {
    let mut off_waited = 0;
    for speed in ["1/16", "1/8T"] {
        for wait in 0..24 {
            let mut runner = sampler_runner("hold");
            runner
                .replace_layer_engine_with_config(0, NativeBehavior::Sequencer, Value::Null, None)
                .unwrap();
            runner.instruments[0].sample_assignments = vec![NativePadAssignment {
                pad: Pad::of_tile(2, 0),
                voice: 1,
                level: None,
                tune_semis: 0,
                tune_cents: 0,
            }];
            let link = &mut runner.layers[0].link;
            (link.scale, link.root) = ("major".into(), "C".into());
            link.arp.mode = ArpMode::Up;
            link.arp.timing = ArpTiming::Free;
            link.arp.speed = ArpSpeed::from_wire_name(speed).unwrap();
            link.stamp_every_tile("2/3", 0);
            link.note_preview = false;
            runner.rebuild_menu();
            runner.refresh_all_layer_links();
            set_menu_number(&mut runner, "transport.swingA", 5);
            set_menu_number(&mut runner, "transport.swingB", 2);
            set_menu_enum(&mut runner, "algorithmStep", "1/2");
            runner.transport.transport = RuntimeTransportState::Stopped;
            super::super::midi_note_in::press_play(&mut runner);
            internal_pulses(&mut runner, 5);
            for pulses in [50, 41 + wait] {
                tile_down(&mut runner, (2, 0));
                tile_up(&mut runner, (2, 0));
                internal_pulses(&mut runner, pulses);
            }
            let waits = !runner.delayed_link_events[0].is_empty();
            off_waited += usize::from(waits && !runner.held_keys.held(0).is_empty());
            set_menu_enum(&mut runner, "algorithmStep", "1/32");
            runner.layers[0].link.root = "D".into();
            runner.refresh_all_layer_links();
            internal_pulses(&mut runner, 96);
            let left = runner.held_keys.held(0);
            assert!(left.is_empty(), "Speed {speed}, pulse {wait}: {left:?}");
        }
    }
    assert!(off_waited > 0);
}
