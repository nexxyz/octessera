//! Every target a source can move, moved by a CC and by a layer slot inside a step: the step
//! builds and searches no menu rows (any reading of the tree panics while it waits), and the
//! next frame shows what a freshly built menu does.

use super::hidden_bound_rows::{runner_in, CONTEXTS, PREFIXES};
use super::*;
use crate::native_menu::{NativeMenuItem, NativeMenuModel};
use crate::MidiControlChange;
use std::collections::{BTreeMap, BTreeSet};

fn offered(runner: &NativeRunner) -> BTreeMap<String, NativeParamBinding> {
    let mut offered = Vec::new();
    offered_bindings(&runner.menu.browsable_root(), &mut offered);
    offered
        .into_iter()
        .map(|binding| (binding.key.clone(), stored_binding(binding)))
        .collect()
}

fn work(runner: &NativeRunner) -> (usize, usize) {
    (runner.menu.root.tree_searches(), runner.menu.rebuild_count)
}

/// Whether the wait for the next pulse, which the boards ask between steps, ends for a frame.
fn next_frame_due(runner: &NativeRunner) -> bool {
    let now = std::time::Instant::now();
    let tick = std::time::Duration::from_millis(33);
    runner.next_timed_display_snapshot_deadline_after(Some(now));
    runner
        .next_continuous_display_snapshot_deadline(now, tick)
        .is_some()
}

/// Plays `play` with the menu behind it, then draws a frame; whether the menu had to catch up.
fn play_and_draw(
    runner: &mut NativeRunner,
    what: &str,
    play: impl FnOnce(&mut NativeRunner),
) -> bool {
    runner.capture_display_scene().unwrap();
    let before = work(runner);
    play(runner);
    let behind = runner.menu.root.closed.get();
    let frame_due = next_frame_due(runner);
    assert!(frame_due || !behind, "{what}");
    assert_eq!(work(runner), before, "{what}");
    runner.capture_display_scene().unwrap();
    behind
}

fn rows(item: &NativeMenuItem, path: &str, out: &mut Vec<String>) {
    let path = format!("{path}/{}", item.label);
    out.push(format!("{path} {:?} {:?}", item.key, item.value));
    for child in &item.children {
        rows(child, &path, out);
    }
}

/// The rows a freshly built menu shows differently.
fn stale_rows(runner: &NativeRunner) -> Vec<String> {
    let mut fresh = NativeMenuModel::new(runner.menu_config());
    for (target, binding) in runner.bound_pickers(|_| true) {
        fresh.show_param_binding(&target, Some(&binding));
    }
    let [shown, built] = [&runner.menu, &fresh].map(|menu| {
        let mut out = Vec::new();
        rows(&menu.root, "", &mut out);
        out
    });
    let differs = |rows: &[String], other: &[String], side: &str| {
        let other: BTreeSet<_> = other.iter().collect();
        let only = rows.iter().filter(|row| !other.contains(row));
        only.map(|row| format!("{side} {row}")).collect::<Vec<_>>()
    };
    let mut stale = differs(&shown, &built, "shown");
    stale.extend(differs(&built, &shown, "built"));
    stale
}

fn send_cc(runner: &mut NativeRunner, value: u8) {
    let cc = runner.midi_cc_mappings[0].cc;
    let change = MidiControlChange::parse(&[0xB0, cc, value]).unwrap();
    runner.send_music_first(change.into()).unwrap();
}

/// One pass over the columns, as the boards play it: the frame waits for the music.
fn play_a_pass(runner: &mut NativeRunner) {
    for _ in 0..GRID_WIDTH {
        let pulses = HostMessage::TransportPulseStep {
            pulses: runner.step_pulses_for_layer(0),
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        };
        runner.send_music_first(pulses).unwrap();
    }
}

/// The targets a CC and a layer slot left the menu behind on.
#[derive(Default)]
struct Moved {
    by_cc: BTreeSet<String>,
    by_slot: BTreeSet<String>,
}

/// Two blocks that stand still in Life while nothing else lives, with tiles in the first and the last column.
const BLOCKS: [[usize; 2]; 8] = [
    [0, 1],
    [1, 1],
    [0, 2],
    [1, 2],
    [6, 5],
    [7, 5],
    [6, 6],
    [7, 6],
];

/// The layer scans its columns and has tiles at both ends, so X passes over its whole range.
fn scan(runner: &mut NativeRunner, link: &NativeLinkLayer) {
    runner.layers[0].link = link.clone();
    super::scan_events::scan_layer(runner, 0);
    for index in 0..GRID_WIDTH * GRID_HEIGHT {
        let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
        if runner.layers[0].engine.model().unwrap().tiles[index] != BLOCKS.contains(&[x, y]) {
            grid_tap(runner, x, y);
        }
    }
    runner.rebuild_menu();
}

fn sweep(mut runner: NativeRunner, prefixes: &[&str], moved: &mut Moved) {
    runner.skip_startup_splash();
    runner.rebuild_menu();
    let offered = offered(&runner);
    let link = runner.layers[0].link.clone();
    scan(&mut runner, &link);
    runner.transport.transport = RuntimeTransportState::Playing;
    for (key, binding) in &offered {
        if !prefixes.iter().any(|prefix| key.starts_with(prefix)) {
            continue;
        }
        let mut behind = false;
        runner.midi_cc_mappings[0].target = Some(binding.clone());
        for value in [0, 127, 64] {
            behind |= play_and_draw(&mut runner, key, |runner| send_cc(runner, value));
        }
        if behind {
            moved.by_cc.insert(key.clone());
        }
        runner.midi_cc_mappings[0].target = None;
        scan(&mut runner, &link);
        runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(binding.clone());
        let behind = play_and_draw(&mut runner, key, play_a_pass);
        runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = None;
        if behind {
            moved.by_slot.insert(key.clone());
        }
    }
    assert_eq!(stale_rows(&runner), Vec::<String>::new());
}

#[test]
fn no_target_a_source_moves_in_a_step_touches_the_menu_before_the_next_frame() {
    let mut moved = Moved::default();
    let mut prefixes = PREFIXES.to_vec();
    prefixes.push("mixer.master.slots.0.");
    for context in CONTEXTS {
        sweep(runner_in(context), &prefixes, &mut moved);
    }
    for switch in [
        "layers.0.link.scanMode",
        "layers.0.link.x.velocity.enabled",
        "layers.0.link.y.velocity.enabled",
        "layers.0.link.intensity.velocity.enabled",
        "layers.0.link.arp.mode",
        "layers.0.link.pitch.xSteps",
        "layers.0.link.pitch.ySteps",
        "layers.0.build.sequencer.levelMode",
        "instruments.0.type",
        "instruments.0.noteBehavior",
        "instruments.0.mixer.route",
        "instruments.0.vibrato.rateMode",
        "instruments.0.sample.velocityLevelsEnabled",
        "instruments.0.sample.selectedSlot",
        "instruments.1.drum.voice",
        "mixer.buses.0.slot1.type",
        "mixer.buses.0.slot1.delay.timeMode",
        "mixer.buses.0.slot1.tremolo.rateMode",
        "mixer.buses.0.slot1.tremolo.phaseLock",
        "mixer.master.slots.0.type",
        "play.fx.type",
    ] {
        assert!(moved.by_cc.contains(switch), "{switch} by CC");
        assert!(moved.by_slot.contains(switch), "{switch} by slot");
    }
}

#[test]
fn no_setting_of_any_behavior_a_source_moves_in_a_step_touches_the_menu() {
    let mut moved = Moved::default();
    for behavior in platform_core::list_native_behavior_ids() {
        sweep(
            runner_in(&[("behaviorId", behavior)]),
            &["layers.0.build."],
            &mut moved,
        );
    }
    assert!(moved.by_cc.len() > 100, "{:#?}", moved.by_cc);
    assert!(moved.by_slot.len() > 100, "{:#?}", moved.by_slot);
}

#[test]
fn a_tile_pressed_under_a_full_screen_signal_leaves_the_waiting_menu_alone() {
    let (mut runner, _) = super::full_screen_signal::open_signal_view("signal.bus.0");
    runner.test_set_midi_enabled(true);
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.rebuild_menu();
    runner.midi_cc_mappings[0].target = offered(&runner).remove("instruments.1.type");
    assert!(runner.midi_cc_mappings[0].target.is_some());
    let behind = play_and_draw(&mut runner, "a press and release", |runner| {
        send_cc(runner, 127);
        for kind in ["grid_press", "grid_release"] {
            let input = HostMessage::DeviceInput {
                input: json!({ "type": kind, "x": 2, "y": 3 }),
                request_snapshot: Some(false),
            };
            runner.send_music_first(input).unwrap();
        }
    });
    assert!(behind);
    assert!(runner.shown_full_screen_signal().is_some());
}

#[test]
fn an_intensity_slot_a_live_press_or_a_key_moves_leaves_the_menu_waiting() {
    let mut runner = super::key_model::keys_layers(true);
    runner.skip_startup_splash();
    runner.test_set_midi_enabled(true);
    runner.midi.notes_in = true;
    runner.rebuild_menu();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.layers[0]
        .param_mods
        .slots_mut(ModulationAxis::Intensity)[0] = offered(&runner).remove("instruments.1.type");
    assert!(runner.layers[0].param_mods.slots(ModulationAxis::Intensity)[0].is_some());
    let press = HostMessage::DeviceInput {
        input: json!({ "type": "grid_press", "x": 2, "y": 3 }),
        request_snapshot: Some(false),
    };
    let key = HostMessage::MidiNote {
        channel: 0,
        note: 60,
        velocity: 1,
    };
    for (what, message) in [("a live press", press), ("a Notes In key", key)] {
        let behind = play_and_draw(&mut runner, what, |runner| {
            runner.send_music_first(message).unwrap();
        });
        assert!(behind, "{what}");
        assert_eq!(stale_rows(&runner), Vec::<String>::new(), "{what}");
    }
}
