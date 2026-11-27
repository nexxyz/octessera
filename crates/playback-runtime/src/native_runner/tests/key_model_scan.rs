//! Scan lanes: `poly` lets every scanned cell play its own note, `mono` gives each lane (a row on
//! a column scan) one note at a time; and what each scan setting change does to them.

use super::scan_events::{scan_runner, set_actions, step};
use super::tempo_modulation::{map_cc, send_cc};
use super::*;

const ON_HOLD_OFF: [TriggerAction; 3] = [
    TriggerAction::NoteOn,
    TriggerAction::NoteOn,
    TriggerAction::NoteOff,
];

/// A Hold Synth row-scanning column 3 lit at `rows`, every row one scale step higher, in
/// `lanes`.
pub(super) fn melody(rows: &[usize], lanes: ScanLanes) -> NativeRunner {
    let mut runner = scan_runner("hold", &[]);
    runner.layers[0].link.scan_axis = ScanAxis::Rows;
    runner.layers[0].link.scan_lanes = lanes;
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    for y in rows {
        grid_tap(&mut runner, 3, *y);
    }
    set_actions(&mut runner, 0, ON_HOLD_OFF);
    runner
}

/// Holds a key on the scan's instrument from another source and returns its note-off.
fn hold_key_on_layer_one(runner: &mut NativeRunner) -> String {
    hold_key(runner, 0, 30);
    "-30".into()
}

#[test]
fn a_mono_lane_plays_a_melody_down_its_column_each_note_replacing_the_last() {
    let mut runner = melody(&[0, 1, 2], ScanLanes::Mono);
    let first = step(&mut runner);
    let [first] = &first[..] else {
        panic!("{first:?}")
    };
    let second = step(&mut runner);
    assert_eq!(second[0], first.replace('+', "-"), "{second:?}");
    assert_eq!(second.len(), 2);
    let third = step(&mut runner);
    assert_eq!(third[0], second[1].replace('+', "-"), "{third:?}");
    let off = step(&mut runner);
    assert_eq!(
        off,
        [third[1].replace('+', "-")],
        "the dark cell's Off ends the lane's last note, not its own pitch"
    );
    assert_eq!(runner.held_keys.held_count(), 0);
}

#[test]
fn poly_lanes_let_every_cell_hold_its_own_note() {
    let mut runner = melody(&[0, 1, 2], ScanLanes::Poly);
    let played = (0..4).flat_map(|_| step(&mut runner)).collect::<Vec<_>>();
    assert_eq!(
        played.iter().filter(|word| word.starts_with('-')).count(),
        0,
        "{played:?}"
    );
    assert_eq!(runner.held_keys.held_count(), 3);
}

/// A column scan's lanes are its rows: rows 2 and 4 play a two-note chord, one note per lane.
#[test]
fn two_mono_lanes_play_a_chord_one_note_each() {
    let mut runner = scan_runner("hold", &[0, 1]);
    runner.layers[0].link.scan_lanes = ScanLanes::Mono;
    set_actions(&mut runner, 0, ON_HOLD_OFF);
    grid_tap(&mut runner, 0, 4);
    grid_tap(&mut runner, 1, 4);
    let chord = step(&mut runner);
    assert_eq!(chord.len(), 2, "{chord:?}");
    let next = step(&mut runner);
    assert_eq!(
        next.len(),
        4,
        "each lane strikes its own note again: {next:?}"
    );
    assert_eq!(runner.held_keys.held_count(), 2);
}

/// With two sections a mono lane is a position along the bar: row 2 of the bottom section and
/// row 6 of the top one share it, so the step that compares (0, 6) with (7, 2) one step before
/// replaces that lane's note, and the next Off ends it.
#[test]
fn a_mono_lane_is_one_position_along_the_bar_in_every_section() {
    let mut runner = scan_runner("hold", &[7]);
    runner.layers[0].link.scan_lanes = ScanLanes::Mono;
    runner.layers[0].link.scan_sections = 2;
    runner.refresh_active_interpretation_profile();
    set_actions(&mut runner, 0, ON_HOLD_OFF);
    grid_tap(&mut runner, 0, 6);
    let played = (0..10).map(|_| step(&mut runner)).collect::<Vec<_>>();
    let [last] = &played[7][..] else {
        panic!("{played:?}")
    };
    let [ended, first] = &played[8][..] else {
        panic!("{played:?}")
    };
    assert_eq!(*ended, last.replace('+', "-"), "{played:?}");
    assert_ne!(first, last);
    assert_eq!(played[9], [first.replace('+', "-")], "{played:?}");
    assert_eq!(runner.held_keys.held_count(), 0);
}

#[test]
/// A flip turns the line round where it is: after rows 0 and 1 it plays row 0 again, and
/// keeps every note it holds.
fn a_scan_dir_flip_turns_the_line_round_and_keeps_every_note() {
    for lanes in [ScanLanes::Mono, ScanLanes::Poly] {
        let mut runner = melody(&[0, 1, 2, 3, 4, 5, 6, 7], lanes);
        let first = step(&mut runner);
        let before = step(&mut runner);
        let last = before.last().unwrap().clone();
        runner.menu.rebuild(runner.menu_config());
        runner
            .edit_menu_key("layers.0.link.scanDirection", 1)
            .unwrap();
        let flip = words_of(&runner.messages_without_snapshot().unwrap());
        assert!(flip.is_empty(), "{lanes:?}: {flip:?}");
        let after = step(&mut runner);
        assert_eq!(after.last(), first.last(), "{lanes:?}: {after:?}");
        if lanes == ScanLanes::Mono {
            assert_eq!(after[0], last.replace('+', "-"), "{after:?}");
        }
    }
}

/// A Build edit after a Scan Dir flip rebuilds the Sequencer's engine with the line where the
/// flip left it, not at its mirror position.
#[test]
fn a_build_edit_after_a_scan_dir_flip_keeps_the_line_where_it_was() {
    let mut runner = melody(&[0], ScanLanes::Poly);
    runner.layers[0].link.scan_axis = ScanAxis::Columns;
    runner.refresh_active_interpretation_profile();
    for _ in 0..3 {
        step(&mut runner);
    }
    runner.menu.rebuild(runner.menu_config());
    runner
        .edit_menu_key("layers.0.link.scanDirection", 1)
        .unwrap();
    let line = || {
        runner.layers[0]
            .engine
            .shown_scan_line()
            .collect::<Vec<_>>()
    };
    let flipped = line();
    runner.layer_behavior_rebuilds = 0;
    assert!(runner
        .menu
        .focus_item_key("layers.0.build.behaviorConfig.advanceSteps"));
    runner.menu.state.editing = true;
    device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );
    assert_eq!(runner.layer_behavior_rebuilds, 1);
    assert_eq!(
        runner.layers[0]
            .engine
            .shown_scan_line()
            .collect::<Vec<_>>(),
        flipped
    );
}

#[test]
fn a_new_scan_axis_releases_everything_and_the_line_starts_fresh() {
    let mut runner = melody(&[0, 1, 2, 3, 4, 5, 6, 7], ScanLanes::Poly);
    let off = hold_key_on_layer_one(&mut runner);
    step(&mut runner);
    step(&mut runner);
    runner.menu.rebuild(runner.menu_config());
    assert!(runner
        .menu
        .set_enum_value_for_key("layers.0.link.scanAxis", "columns"));
    runner
        .apply_or_schedule_menu_key("layers.0.link.scanAxis")
        .unwrap();
    let released = words_of(&runner.messages_without_snapshot().unwrap());
    assert!(released.contains(&off), "{released:?}");
    assert_eq!(runner.held_keys.held_count(), 0);
}

#[test]
/// A Sections change moves where the line plays, so it drains the layer's instruments.
fn a_sections_change_drains_the_layers_instruments() {
    let mut runner = melody(&[0, 1, 2, 3, 4, 5, 6, 7], ScanLanes::Mono);
    let other = hold_key_on_layer_one(&mut runner);
    let played = step(&mut runner);
    runner.menu.rebuild(runner.menu_config());
    runner
        .edit_menu_key("layers.0.link.scanSections", 1)
        .unwrap();
    let ended = words_of(&runner.messages_without_snapshot().unwrap());
    assert!(ended.contains(&played[0].replace('+', "-")), "{ended:?}");
    assert!(ended.contains(&other), "{ended:?}");
    assert_eq!(runner.held_keys.held_count(), 0);
}

#[test]
fn scan_mode_off_releases_the_layers_notes() {
    let mut runner = melody(&[0, 1, 2, 3, 4, 5, 6, 7], ScanLanes::Mono);
    let played = step(&mut runner);
    runner.menu.rebuild(runner.menu_config());
    runner.edit_menu_key("layers.0.link.scanMode", -1).unwrap();
    let released = words_of(&runner.messages_without_snapshot().unwrap());
    assert_eq!(released, [played[0].replace('+', "-")]);
}

/// A CC on a scan setting acts as the menu edit does: Scan Dir keeps the notes, Scan Axis ends
/// them.
#[test]
fn a_cc_on_a_scan_setting_acts_as_its_menu_edit() {
    for (field, releases) in [("scanDirection", false), ("scanAxis", true)] {
        let mut runner = melody(&[0, 1, 2, 3, 4, 5, 6, 7], ScanLanes::Poly);
        runner.test_set_midi_enabled(true);
        let played = step(&mut runner);
        map_cc(&mut runner, 0, &format!("layers.0.link.{field}"));
        let messages = send_cc(&mut runner, 1, 127);
        let mut released = words_of(&messages);
        released.extend(words_of(&runner.messages_without_snapshot().unwrap()));
        assert_eq!(
            released.contains(&played[0].replace('+', "-")),
            releases,
            "{field}: {released:?}"
        );
    }
}

fn words_of(messages: &[RunnerMessage]) -> Vec<String> {
    super::key_model::words(messages, false)
}

/// Mono, On and Hold Delay 2, Off Delay 0: B's early Off drops B's pending press but not the
/// release of A queued with it, so A still ends.
#[test]
fn a_pending_mono_release_survives_a_cancelled_press() {
    let mut runner = melody(&[0, 1], ScanLanes::Mono);
    runner.layers[0].link.activate_timing.delay_steps = 2;
    runner.layers[0].link.stable_timing.delay_steps = 2;
    runner.refresh_active_mapping_config();
    let played = (0..6).flat_map(|_| step(&mut runner)).collect::<Vec<_>>();
    let a = played.first().cloned().unwrap();
    assert!(played.contains(&a.replace('+', "-")), "{played:?}");
    assert_eq!(runner.held_keys.held_count(), 0, "{played:?}");
}

/// Lanes takes bindings like the other scan rows: a CC turning mono to poly ends each mono
/// lane's last note, as the menu edit does.
#[test]
fn a_cc_on_lanes_ends_the_mono_lanes_notes() {
    let mut runner = melody(&[0, 1, 2, 3, 4, 5, 6, 7], ScanLanes::Mono);
    runner.test_set_midi_enabled(true);
    let played = step(&mut runner);
    map_cc(&mut runner, 0, "layers.0.link.scanLanes");
    let mut ended = words_of(&send_cc(&mut runner, 1, 0));
    ended.extend(words_of(&runner.messages_without_snapshot().unwrap()));
    assert_eq!(runner.layers[0].link.scan_lanes, ScanLanes::Poly);
    assert_eq!(ended, [played[0].replace('+', "-")]);
}

/// A poly column scan of a Hold Synth with no pitch steps, so every lane plays one key, On Delay 1
/// and Off Delay 0, with `lit` lit.
fn delayed_poly_scan(lit: &[(usize, usize)]) -> NativeRunner {
    let mut runner = scan_runner("hold", &[]);
    let link = &mut runner.layers[0].link;
    link.scan_lanes = ScanLanes::Poly;
    link.x_pitch_enabled = false;
    link.y_pitch_enabled = false;
    link.activate_timing.delay_steps = 1;
    set_actions(
        &mut runner,
        0,
        [
            TriggerAction::NoteOn,
            TriggerAction::None,
            TriggerAction::NoteOff,
        ],
    );
    runner.refresh_active_interpretation_profile();
    for (x, y) in lit {
        grid_tap(&mut runner, *x, *y);
    }
    runner
}

/// Runs a lap, darkens `lit`, runs two more laps and returns what the first lap played.
fn lap_then_dark(runner: &mut NativeRunner, lit: &[(usize, usize)]) -> Vec<String> {
    let lap = (0..GRID_WIDTH).flat_map(|_| step(runner)).collect();
    for (x, y) in lit {
        grid_tap(runner, *x, *y);
    }
    for _ in 0..2 * GRID_WIDTH {
        step(runner);
    }
    lap
}

/// (0, 2) and (1, 2) lit: the On delayed to (1, 2)'s step sounds, and the Off from (2, 2) ends
/// it though another tile sent it.
#[test]
fn a_poly_scans_delayed_on_sounds_and_ends_with_its_lanes_off() {
    let lit = [(0, 2), (1, 2)];
    let mut runner = delayed_poly_scan(&lit);
    let lap = lap_then_dark(&mut runner, &lit);
    let on = lap.iter().position(|word| word.starts_with('+'));
    let off = lap.iter().position(|word| word.starts_with('-'));
    assert!(on.is_some() && on < off, "{lap:?}");
    assert_eq!(runner.held_keys.held_count(), 0);
}

/// (0, 2) alone and (0, 5) with (1, 5), all on one key: row 2's Off from (1, 2) drops only row
/// 2's delayed On, so row 5's note sounds and ends.
#[test]
fn a_poly_scans_off_drops_only_its_own_lanes_delayed_on() {
    let lit = [(0, 2), (0, 5), (1, 5)];
    let mut runner = delayed_poly_scan(&lit);
    let lap = lap_then_dark(&mut runner, &lit);
    assert_eq!(
        lap.iter().filter(|word| word.starts_with('+')).count(),
        1,
        "{lap:?}"
    );
    assert_eq!(runner.held_keys.held_count(), 0);
}

/// A step-quantized Keys tile on a scan lights only at the next step, so tapped again while still
/// lit its press previews the note, and its finger-up, which darkens the tile only at the next
/// step, where the scan plays no Off for it, still ends the preview.
#[test]
fn a_quantized_keys_preview_on_a_scan_ends_on_its_finger_up() {
    for lanes in [ScanLanes::Mono, ScanLanes::Poly] {
        let mut runner = scan_runner("hold", &[]);
        let config = json!({ "quantize": "step" });
        runner
            .replace_layer_engine_with_config(0, NativeBehavior::Keys, config, None)
            .unwrap();
        let link = &mut runner.layers[0].link;
        link.scan_axis = ScanAxis::Rows;
        link.scan_lanes = lanes;
        link.note_preview = true;
        runner.refresh_active_mapping_config();
        runner.refresh_active_interpretation_profile();
        let tap = |runner: &mut NativeRunner| {
            for input in [
                platform_core::DeviceInput::GridPress { x: 5, y: 6 },
                platform_core::DeviceInput::GridRelease { x: 5, y: 6 },
            ] {
                let result = runner.layer_engine_input_result(0, input).unwrap();
                runner.messages_with_layer_input_result(0, result).unwrap();
            }
        };
        tap(&mut runner);
        step(&mut runner);
        tap(&mut runner);
        for _ in 0..20 {
            step(&mut runner);
        }
        assert_eq!(runner.held_keys.held(0), Vec::<u8>::new(), "{lanes:?}");
    }
}

/// A press whose layer has a drain waiting takes it first, as the next event: a Lanes change from
/// the line's own X binding, then a quantized tile tapped again on the scan. The press's own Note
/// Preview note sounds after that drain, so its finger-up must still end it.
#[test]
fn a_preview_pressed_as_its_layer_drains_ends_on_its_finger_up() {
    let mut runner = scan_runner("hold", &[]);
    let config = json!({ "quantize": "step" });
    runner
        .replace_layer_engine_with_config(0, NativeBehavior::Keys, config, None)
        .unwrap();
    let link = &mut runner.layers[0].link;
    link.scan_lanes = ScanLanes::Mono;
    link.note_preview = true;
    link.x_pitch_enabled = false;
    runner.layers[0].param_mods.x[0] = Some(NativeParamBinding {
        key: "layers.0.link.scanLanes".into(),
        label: None,
        kind: "enum".into(),
        min: None,
        max: None,
        step: None,
        user_min: None,
        user_max: None,
        options: vec!["poly".into(), "mono".into()],
        invert: false,
    });
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    let tap = |runner: &mut NativeRunner| {
        for input in [
            platform_core::DeviceInput::GridPress { x: 2, y: 5 },
            platform_core::DeviceInput::GridRelease { x: 2, y: 5 },
        ] {
            let result = runner.layer_engine_input_result(0, input).unwrap();
            runner.messages_with_layer_input_result(0, result).unwrap();
        }
    };
    step(&mut runner);
    step(&mut runner);
    tap(&mut runner);
    assert_eq!(step(&mut runner), ["+71"], "the line plays the tapped tile");
    assert_eq!(runner.layers[0].link.scan_lanes, ScanLanes::Poly);
    tap(&mut runner);
    for _ in 0..6 {
        step(&mut runner);
    }
    assert_eq!(runner.held_keys.held(0), Vec::<u8>::new());
}

/// Panic forgets the previews it ends, so a finger-up after it releases nothing: here not the
/// Notes In key that took up the previewed pitch since.
#[test]
fn a_preview_finger_up_after_panic_releases_nothing() {
    let mut runner = scan_runner("hold", &[]);
    let config = json!({ "quantize": "step" });
    runner
        .replace_layer_engine_with_config(0, NativeBehavior::Keys, config, None)
        .unwrap();
    runner.layers[0].link.note_preview = true;
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    runner.test_set_midi_enabled(true);
    runner.midi.notes_in = true;
    let input = |runner: &mut NativeRunner, input| {
        let result = runner.layer_engine_input_result(0, input).unwrap();
        runner.messages_with_layer_input_result(0, result).unwrap();
    };
    // A quantized tile tapped once lights at the next step, where a second press previews it;
    // its finger-up darkens nothing at once, so only the preview's own Off could play.
    input(
        &mut runner,
        platform_core::DeviceInput::GridPress { x: 2, y: 5 },
    );
    input(
        &mut runner,
        platform_core::DeviceInput::GridRelease { x: 2, y: 5 },
    );
    step(&mut runner);
    input(
        &mut runner,
        platform_core::DeviceInput::GridPress { x: 2, y: 5 },
    );
    let [pitch] = runner.held_keys.held(0)[..] else {
        panic!("{:?}", runner.held_keys.held(0))
    };
    runner
        .execute_platform_action(crate::native_menu::PlatformAction::MidiPanic)
        .unwrap();
    let note = crate::runtime::MidiNote {
        channel: 0,
        note: pitch,
        velocity: 100,
    };
    runner.send_midi_note(note).unwrap();
    input(
        &mut runner,
        platform_core::DeviceInput::GridRelease { x: 2, y: 5 },
    );
    assert_eq!(runner.held_keys.held(0), [pitch]);
}
