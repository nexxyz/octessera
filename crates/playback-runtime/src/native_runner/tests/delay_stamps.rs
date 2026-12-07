//! Delay Stamps: every event a tile plays waits for its own tile's stamp, a fraction of the step,
//! its Retrig splits the rest of the step into even hits, and a scan's event follows the tile under
//! the line.

use super::scan_events::{scan_runner, set_actions};
use super::*;

mod upgrade;

const ON_OFF: [TriggerAction; 3] = [
    TriggerAction::NoteOn,
    TriggerAction::None,
    TriggerAction::NoteOff,
];

const ON_ONLY: [TriggerAction; 3] = [
    TriggerAction::NoteOn,
    TriggerAction::None,
    TriggerAction::None,
];

/// When each note-on (`+60`) and note-off (`-60`) of the next `pulses` pulses sounds, in pulses
/// since Play.
fn event_times(runner: &mut NativeRunner, pulses: u32) -> Vec<(f64, String)> {
    let pulse_nanos = 60e9 / 24.0 / runner.clock_bpm();
    let mut times = Vec::new();
    for _ in 0..pulses {
        let messages = internal_pulses(runner, 1);
        let pulse = runner.transport.current_ppqn_pulse as f64;
        let mut offset = 0.0;
        for message in messages {
            match message {
                RunnerMessage::SequencedOffset { nanos } => offset = nanos as f64 / pulse_nanos,
                RunnerMessage::MusicalEvents { events } => {
                    let time = ((pulse + offset) * 1000.0).round() / 1000.0;
                    times.extend(events.iter().filter_map(|event| match event {
                        MusicalEvent::NoteOn { note, .. } => Some((time, format!("+{note}"))),
                        MusicalEvent::NoteOff { note, .. } => Some((time, format!("-{note}"))),
                        MusicalEvent::Cc { .. } => None,
                    }));
                }
                _ => {}
            }
        }
    }
    times
}

/// Column 1 of the scanned row is lit; it and the dark column 2 after it carry the stamps given,
/// stamp 1 with Delay 1/2 and stamp 2 with Delay 2/3.
fn scan_with_stamps(lanes: ScanLanes, lit_stamp: u8, dark_stamp: u8) -> NativeRunner {
    let mut runner = scan_runner("hold", &[1]);
    set_actions(&mut runner, 0, ON_OFF);
    let link = &mut runner.layers[0].link;
    link.scan_lanes = lanes;
    link.set_stamp(1, "1/2", 0);
    link.set_stamp(2, "2/3", 0);
    link.paint_tile(1, 2, lit_stamp);
    link.paint_tile(2, 2, dark_stamp);
    runner.refresh_active_interpretation_profile();
    runner
}

/// On a 1/16 scan, six pulses a step, the lit tile's On waits half its step and the dark tile's
/// Off two thirds of its own, or none when the dark tile carries no stamp, so the On always sounds
/// before the Off.
#[test]
fn a_scans_on_waits_for_the_lit_tiles_stamp_and_its_off_for_the_dark_tiles() {
    for lanes in [ScanLanes::Poly, ScanLanes::Mono] {
        let plain = event_times(&mut scan_with_stamps(lanes, 0, 0), 24);
        assert_eq!(plain.len(), 2, "{lanes:?}: {plain:?}");
        let expected = |off: f64| {
            vec![
                (plain[0].0 + 3.0, plain[0].1.clone()),
                (plain[1].0 + off, plain[1].1.clone()),
            ]
        };
        let both = event_times(&mut scan_with_stamps(lanes, 1, 2), 24);
        let on_only = event_times(&mut scan_with_stamps(lanes, 1, 0), 24);
        assert_eq!(both, expected(4.0), "{lanes:?}");
        assert_eq!(on_only, expected(0.0), "{lanes:?}");
    }
}

/// Mono lanes, a Hold row playing notes, the run at columns 1 and 2 with columns 2 and 3 stamped
/// Delay 1/2: the lane's next note-on ends its last note on the lit tile's stamp, together with
/// the press that replaces it, and the dark column 3 on the same stamp ends that note after it.
#[test]
fn a_mono_lanes_replacing_off_waits_with_the_new_note_on() {
    let run = |stamped: bool| {
        let mut runner = scan_runner("hold", &[1, 2]);
        set_actions(
            &mut runner,
            0,
            [
                TriggerAction::NoteOn,
                TriggerAction::NoteOn,
                TriggerAction::NoteOff,
            ],
        );
        let link = &mut runner.layers[0].link;
        link.scan_lanes = ScanLanes::Mono;
        link.x.pitch_enabled = true;
        link.x.pitch_steps = 1;
        if stamped {
            link.set_stamp(1, "1/2", 0);
            link.paint_tile(2, 2, 1);
            link.paint_tile(3, 2, 1);
        }
        runner.refresh_active_mapping_config();
        runner.refresh_active_interpretation_profile();
        event_times(&mut runner, 32)
    };
    let plain = run(false);
    let words = plain
        .iter()
        .map(|(_, word)| word.clone())
        .collect::<Vec<_>>();
    assert_eq!(words.len(), 4, "{plain:?}");
    assert_eq!(words[1], words[0].replace('+', "-"));
    assert_eq!(words[3], words[2].replace('+', "-"));
    assert_eq!(
        plain[1].0, plain[2].0,
        "the replacing Off sounds with the new On"
    );
    let later = |index: usize| if index == 0 { 0.0 } else { 3.0 };
    let expected = plain
        .iter()
        .enumerate()
        .map(|(index, (time, word))| (time + later(index), word.clone()))
        .collect::<Vec<_>>();
    assert_eq!(run(true), expected);
}

/// Delay 1/4 and Retrig 2 on the one lit tile of a 1/16 scan: its On lands a pulse and a half
/// into the step, and the rest of the step, four and a half pulses, splits into three even hits.
#[test]
fn retrig_copies_split_the_rest_of_the_step_after_the_delay() {
    let times = [("0", 0), ("1/4", 2)].map(|(delay, retrig)| {
        let mut runner = scan_runner("oneshot", &[0]);
        set_actions(&mut runner, 0, ON_ONLY);
        let link = &mut runner.layers[0].link;
        link.set_stamp(1, delay, retrig);
        link.paint_tile(0, 2, 1);
        event_times(&mut runner, 12)
            .into_iter()
            .filter(|(_, word)| word.starts_with('+'))
            .map(|(time, _)| time)
            .collect::<Vec<_>>()
    });
    let step = times[0][0];
    assert_eq!(times[1], [step + 1.5, step + 3.0, step + 4.5]);
}

/// Probability is rolled once per original event: at 50% each lap's On of the one lit tile
/// either plays with both its Retrig copies or not at all.
#[test]
fn retrig_copies_never_roll_probability_again() {
    let mut runner = scan_runner("oneshot", &[0]);
    set_actions(&mut runner, 0, ON_ONLY);
    let link = &mut runner.layers[0].link;
    link.trigger_probability_mode = TriggerProbabilityMode::Custom;
    link.trigger_probability_low_pct = 50;
    link.stamp_every_tile("0", 2);
    runner.layers[0].trigger_probability_map = [TileProbability::Low; GRID_WIDTH * GRID_HEIGHT];
    let laps = 40;
    let lap_pulses = GRID_WIDTH as u32 * runner.step_pulses_for_layer(0);
    let mut per_lap = vec![0; laps];
    for (time, word) in event_times(&mut runner, laps as u32 * lap_pulses) {
        if word.starts_with('+') {
            per_lap[(time as u32 / lap_pulses) as usize] += 1;
        }
    }
    assert!(
        per_lap.iter().all(|ons| [0, 3].contains(ons)),
        "{per_lap:?}"
    );
    let played = per_lap.iter().filter(|ons| **ons == 3).count();
    assert!(
        (5..laps - 5).contains(&played),
        "{played} of {laps} laps played"
    );
}

fn grid_press(runner: &mut NativeRunner, x: usize, y: usize) {
    device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }));
    device_input(runner, json!({ "type": "grid_release", "x": x, "y": y }));
}

/// Delay Stamps Assign works as Trigger Prob. Assign does: a press steps a tile through none and
/// stamps 1 to 4, Shift stamps the pressed tile's next stamp on its row and Shift+Fn on its
/// column, and the grid shows each stamp's color with none dark.
#[test]
fn map_stamp_grid_cycles_a_tile_row_and_column_and_shows_the_stamp_colors() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .execute_platform_action(crate::native_menu::PlatformAction::DelayStampAssign(0))
        .unwrap();
    let stamps = |runner: &NativeRunner, x, y| runner.layers[0].link.tile_delay_stamp(x, y);
    let cycle = (0..5)
        .map(|_| {
            grid_press(&mut runner, 2, 3);
            stamps(&runner, 2, 3)
        })
        .collect::<Vec<_>>();
    assert_eq!(cycle, [1, 2, 3, 4, 0]);

    runner.display.ui.shift_held = true;
    grid_press(&mut runner, 1, 4);
    assert!((0..GRID_WIDTH).all(|x| stamps(&runner, x, 4) == 1));
    runner.display.ui.shift_held = false;
    runner.display.ui.combined_modifier_held = true;
    grid_press(&mut runner, 6, 4);
    assert!((0..GRID_HEIGHT).all(|y| stamps(&runner, 6, y) == 2));
    runner.display.ui.combined_modifier_held = false;
    for _ in 0..3 {
        grid_press(&mut runner, 0, 0);
    }

    let tiles = led_tiles(&runner.snapshot().unwrap());
    let color = |x: usize, y: usize| tiles[display_index(x, y)].clone();
    assert_eq!(color(1, 4), led_rgb(platform_core::palette::BLUE));
    assert_eq!(color(6, 0), led_rgb(platform_core::palette::MAGENTA));
    assert_eq!(color(0, 0), led_rgb(platform_core::palette::YELLOW));
    assert_eq!(color(3, 3), led_rgb(platform_core::palette::BLACK));
}

fn stamp_group_label(runner: &NativeRunner, stamp: usize) -> String {
    fn find(item: &crate::native_menu::NativeMenuItem, key: &str) -> Option<String> {
        if item
            .children
            .iter()
            .any(|child| child.key.as_deref() == Some(key))
        {
            return Some(item.label.clone());
        }
        item.children.iter().find_map(|child| find(child, key))
    }
    find(
        &runner.menu.root,
        &format!("layers.0.link.delayStamps.{stamp}.delay"),
    )
    .unwrap()
}

/// Each stamp's group row shows its values, and follows a menu edit.
#[test]
fn stamp_group_rows_show_their_values_after_an_edit() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert_eq!(stamp_group_label(&runner, 1), "Stamp 2  d0");
    let key = "layers.0.link.delayStamps.1.retriggerCount";
    assert!(runner.menu.set_number_value_for_key(key, 3));
    runner.apply_or_schedule_menu_key(key).unwrap();
    assert_eq!(stamp_group_label(&runner, 1), "Stamp 2  d0 r3");
}

/// Every stamp's Delay and Retrig is a binding target, as other numeric Link rows are: an Aux,
/// LFO, CC, Fader or X/Y slot bound to it moves the stamp and its group row follows.
#[test]
fn every_stamp_value_is_a_binding_target() {
    use crate::native_runner::modulation::target::{classify_key, TargetValueKind};
    for stamp in 0..4 {
        let key = |field: &str| format!("layers.0.link.delayStamps.{stamp}.{field}");
        let kind = |field: &str| classify_key(&key(field)).map(|(kind, ..)| kind);
        assert_eq!(kind("delay"), Some(TargetValueKind::Enum), "stamp {stamp}");
        assert_eq!(
            kind("retriggerCount"),
            Some(TargetValueKind::Numeric),
            "stamp {stamp}"
        );
    }
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut deltas = std::collections::BTreeMap::new();
    for (field, value) in [("retriggerCount", json!(3)), ("delay", json!("1/4"))] {
        let key = format!("layers.0.link.delayStamps.1.{field}");
        assert!(
            runner.apply_param_binding_value(&key, value, &mut deltas),
            "{field}"
        );
    }
    assert_eq!(runner.layers[0].link.stamp_timing(2).retrigger_count, 3);
    assert_eq!(stamp_group_label(&runner, 1), "Stamp 2  d1/4 r3");
}

/// A binding names the stamp it moves, so an Aux, LFO or CC row bound to stamp 1's Delay reads
/// apart from one bound to stamp 2's.
#[test]
fn stamp_bindings_name_their_stamp() {
    let runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let label = |key: &str| {
        runner
            .menu
            .binding_spec_for_key(key)
            .unwrap()
            .label
            .unwrap()
    };
    let key = |stamp: usize, field: &str| format!("layers.0.link.delayStamps.{stamp}.{field}");
    assert_eq!(label(&key(0, "delay")), "S1 Delay");
    assert_eq!(label(&key(1, "delay")), "S2 Delay");
    assert_eq!(label(&key(0, "retriggerCount")), "S1 Retrig");
    assert_eq!(label(&key(3, "retriggerCount")), "S4 Retrig");
}
