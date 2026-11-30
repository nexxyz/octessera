//! Note Preview on a scanning layer: the line, not the lit tile, holds a scan's notes, so a press
//! previews its tile until the finger lets go.

use super::super::play_pages::{play_page_at, PlayBank};
use super::scan_events::{scan_runner, set_actions, step};
use super::*;

/// A Hold Sequencer scan with Note Preview on, playing or stopped: pressing a dark tile lights it
/// and plays its note, and letting go ends that note while the tile stays lit.
#[test]
fn a_previewed_press_on_a_scan_ends_on_finger_up() {
    for playing in [true, false] {
        let mut runner = scan_runner("hold", &[]);
        set_actions(&mut runner, 0, [TriggerAction::NoteOn; 3]);
        runner.layers[0].link.note_preview = true;
        runner.refresh_active_interpretation_profile();
        if !playing {
            runner.transport.transport = RuntimeTransportState::Stopped;
        }
        let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 3, "y": 2 }));
        let on = words(&press, false);
        assert_eq!(on.len(), 1, "playing {playing}: {on:?}");
        let release = device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 3, "y": 2 }),
        );
        assert_eq!(
            words(&release, false),
            [on[0].replace('+', "-")],
            "playing {playing}"
        );
        assert_eq!(runner.held_keys.held_count(), 0, "playing {playing}");
        assert!(runner.layers[0].engine.model().unwrap().tiles[2 * GRID_WIDTH + 3]);
    }
}

const ON_OFF: [TriggerAction; 3] = [
    TriggerAction::NoteOn,
    TriggerAction::None,
    TriggerAction::NoteOff,
];

/// Row 2 lit at columns 5-6 on one pitch: a finger held on (2, 2) while the line strikes the run
/// plays its preview's Off on letting go, which ends the key the line struck in between.
#[test]
fn a_finger_up_ends_a_key_the_line_struck_in_between() {
    let mut runner = scan_runner("hold", &[5, 6]);
    set_actions(&mut runner, 0, ON_OFF);
    runner.layers[0].link.note_preview = true;
    runner.refresh_active_interpretation_profile();
    for _ in 0..4 {
        step(&mut runner);
    }
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 2 }));
    let note = words(&press, false)[0].trim_start_matches('+').to_string();
    step(&mut runner);
    assert!(step(&mut runner).contains(&format!("+{note}")));
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 2 }),
    );
    assert_eq!(words(&release, false), [format!("-{note}")], "{release:?}");
    assert_eq!(runner.held_keys.held_count(), 0);
}

fn stamped_pad_scan(kind: InstrumentType) -> NativeRunner {
    let mut runner = scan_runner("hold", &[5, 6, 7]);
    set_actions(&mut runner, 0, ON_OFF);
    let instrument = &mut runner.instruments[0];
    instrument.kind = kind;
    let stamps = [(2, 1), (5, 2), (6, 2), (7, 2)];
    instrument.sample_assignments = stamps
        .iter()
        .map(|&(x, sample_slot)| NativeSampleAssignment {
            x,
            y: 2,
            sample_slot,
            level: None,
            tune_semis: 0,
            tune_cents: 0,
        })
        .collect();
    instrument.drum_config["assignments"] = json!(stamps
        .iter()
        .map(|&(x, voice)| json!({ "x": x, "y": 2, "voice": voice }))
        .collect::<Vec<_>>());
    runner.layers[0].link.note_preview = true;
    runner.sync_engine_runtime_config();
    runner.refresh_active_interpretation_profile();
    runner
}

fn tile_hits(messages: &[RunnerMessage]) -> Vec<crate::protocol::TileHit> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::TileHits { hits } => Some(hits.clone()),
            _ => None,
        })
        .flatten()
        .collect()
}

/// A Hold Sampler scan: (2, 2) plays sample 1 and the run at columns 5-7 sample 2 on the same
/// note. A finger held on (2, 2) while the line strikes (5, 2) still ends sample 1 on letting
/// go, as the line's note is another pad's key.
#[test]
fn a_finger_up_ends_its_pad_while_the_line_strikes_the_same_note_on_another() {
    let mut runner = stamped_pad_scan(InstrumentType::Sampler);
    for _ in 0..4 {
        scan_step(&mut runner);
    }
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 2 }));
    assert_eq!(runner.held_keys.held_count(), 1);
    scan_step(&mut runner);
    scan_step(&mut runner);
    assert_eq!(runner.held_keys.held_count(), 2);
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 2 }),
    );
    assert_eq!(runner.held_keys.held_count(), 1);
}

/// The same on a One-Shot Drum whose Note Off cuts: letting go of (2, 2) cuts its voice while
/// the line plays voice 2 on the same note.
#[test]
fn a_drum_finger_up_cuts_its_voice_while_the_line_strikes_another() {
    let mut runner = stamped_pad_scan(InstrumentType::Drum);
    runner.instruments[0].note_behavior = NoteBehavior::Oneshot;
    runner.instruments[0].note_off_cuts = true;
    runner.sync_engine_runtime_config();
    for _ in 0..4 {
        scan_step(&mut runner);
    }
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 2 }));
    scan_step(&mut runner);
    scan_step(&mut runner);
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 2 }),
    );
    let cuts = tile_hits(&release)
        .into_iter()
        .map(|hit| (hit.voice, hit.velocity))
        .collect::<Vec<_>>();
    assert_eq!(cuts, [(1, 0)]);
}

fn scan_step(runner: &mut NativeRunner) {
    internal_pulses(runner, runner.step_pulses_for_layer(0));
}

/// A stopped Hold Sequencer scan with Note Preview on, (3, 2) held down.
fn held_preview() -> (NativeRunner, String) {
    let mut runner = scan_runner("hold", &[]);
    runner.transport.transport = RuntimeTransportState::Stopped;
    set_actions(&mut runner, 0, ON_OFF);
    runner.layers[0].link.note_preview = true;
    runner.refresh_active_interpretation_profile();
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 3, "y": 2 }));
    let on = words(&press, false);
    assert_eq!(on.len(), 1, "{on:?}");
    (runner, on[0].replace('+', "-"))
}

/// Picking another layer while the finger is down ends the previewed note at once; letting go
/// after it ends nothing.
#[test]
fn a_layer_switch_ends_the_preview() {
    let (mut runner, off) = held_preview();
    let switch = fn_grid_tap(&mut runner, 0, display_layer_index_from_y(1));
    assert_eq!(runner.active_layer_index, 1);
    assert_eq!(words(&switch, false), [off]);
    assert_eq!(runner.held_keys.held_count(), 0);
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 3, "y": 2 }),
    );
    assert!(words(&release, false).is_empty());
}

/// Opening a Play page while the finger is down ends the previewed note at once; letting go
/// after it ends nothing.
#[test]
fn an_opened_play_page_ends_the_preview() {
    let (mut runner, off) = held_preview();
    let row = (0..GRID_HEIGHT)
        .find(|row| play_page_at(PlayBank::Technical, *row).is_some())
        .unwrap();
    let switch = fn_grid_tap(&mut runner, GRID_WIDTH - 1, row);
    assert_ne!(runner.active_play_mode, ActivePlayMode::None);
    assert_eq!(words(&switch, false), [off]);
    assert_eq!(runner.held_keys.held_count(), 0);
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 3, "y": 2 }),
    );
    assert!(words(&release, false).is_empty());
}

/// Entering Drum or MIDI Drum assign from its menu row while the finger is down ends the
/// previewed note at once; letting go after it ends nothing.
#[test]
fn entering_drum_assign_ends_the_preview() {
    for (kind, key) in [
        (InstrumentType::Drum, "drum.assign.1.0"),
        (InstrumentType::MidiDrum, "midiDrum.assign.1"),
    ] {
        let (mut runner, off) = held_preview();
        runner.instruments[1].kind = kind;
        runner.menu.rebuild(runner.menu_config());
        assert!(runner.menu.focus_item_key(key), "{key}");
        let enter = device_input(
            &mut runner,
            json!({ "type": "encoder_press", "id": "main" }),
        );
        assert!(runner.grid_assign.is_some(), "{kind:?}");
        assert_eq!(words(&enter, false), std::slice::from_ref(&off), "{kind:?}");
        assert_eq!(runner.held_keys.held_count(), 0, "{kind:?}");
        let release = device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 3, "y": 2 }),
        );
        assert!(words(&release, false).is_empty(), "{kind:?}");
    }
}

/// Holds Fn and taps tile `x`, `y` through device input, as picking a layer or a Play page does.
fn fn_grid_tap(runner: &mut NativeRunner, x: usize, y: usize) -> Vec<RunnerMessage> {
    [
        json!({ "type": "button_fn", "pressed": true }),
        json!({ "type": "grid_press", "x": x, "y": y }),
        json!({ "type": "grid_release", "x": x, "y": y }),
        json!({ "type": "button_fn", "pressed": false }),
    ]
    .into_iter()
    .flat_map(|input| device_input(runner, input))
    .collect()
}

/// In mono lanes a line note in another lane leaves the preview's lane alone: letting go of
/// (2, 2) still ends its note while the line holds (5, 4).
#[test]
fn a_mono_finger_up_ends_the_preview_while_the_line_plays_another_lane() {
    let mut runner = scan_runner("hold", &[]);
    grid_tap(&mut runner, 5, 4);
    set_actions(&mut runner, 0, ON_OFF);
    runner.layers[0].link.scan_lanes = ScanLanes::Mono;
    runner.layers[0].link.note_preview = true;
    runner.refresh_active_interpretation_profile();
    for _ in 0..4 {
        step(&mut runner);
    }
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 2 }));
    let on = words(&press, false);
    assert_eq!(on.len(), 1, "{on:?}");
    let line = step(&mut runner);
    let line = line
        .iter()
        .chain(&step(&mut runner))
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(line.len(), 1, "the line strikes (5, 4): {line:?}");
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 2 }),
    );
    assert_eq!(words(&release, false), [on[0].replace('+', "-")]);
    assert_eq!(runner.held_keys.held_count(), 1);
}

/// Turning Note Preview off while a finger is down leaves the previewed note sounding, and the
/// finger-up ends it.
#[test]
fn a_finger_up_after_note_preview_turned_off_ends_the_preview() {
    let mut runner = scan_runner("hold", &[]);
    set_actions(&mut runner, 0, ON_OFF);
    runner.layers[0].link.note_preview = true;
    runner.refresh_active_interpretation_profile();
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 3, "y": 2 }));
    let on = words(&press, false);
    runner.menu.rebuild(runner.menu_config());
    runner
        .edit_menu_key("layers.0.link.notePreview", -1)
        .unwrap();
    assert!(words(&runner.messages_without_snapshot().unwrap(), false).is_empty());
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 3, "y": 2 }),
    );
    assert_eq!(words(&release, false), [on[0].replace('+', "-")]);
}

/// Keys scanning with Note Preview on: a press's release darkens its tile and plays its own Off,
/// so letting go ends the note once.
#[test]
fn a_keys_finger_up_on_a_scan_ends_its_note_once() {
    let mut runner = scan_runner("hold", &[]);
    runner
        .replace_layer_engine_with_config(0, NativeBehavior::Keys, Value::Null, None)
        .unwrap();
    set_actions(&mut runner, 0, ON_OFF);
    runner.layers[0].link.note_preview = true;
    runner.refresh_active_interpretation_profile();
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 3, "y": 2 }));
    let on = words(&press, false);
    assert_eq!(on.len(), 1, "{on:?}");
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 3, "y": 2 }),
    );
    assert_eq!(words(&release, false), [on[0].replace('+', "-")]);
}

/// A finger-up takes its press's preview whatever changed while the finger was down, Note
/// Preview turned off or scanning stopped, so no stale preview is left for a later finger-up.
#[test]
fn a_finger_up_takes_its_preview_even_when_its_release_no_longer_maps() {
    for (key, delta) in [
        ("layers.0.link.notePreview", -1),
        ("layers.0.link.scanMode", -1),
    ] {
        let mut runner = scan_runner("hold", &[]);
        set_actions(&mut runner, 0, ON_OFF);
        runner.layers[0].link.note_preview = true;
        runner.refresh_active_interpretation_profile();
        device_input(&mut runner, json!({ "type": "grid_press", "x": 3, "y": 2 }));
        runner.menu.rebuild(runner.menu_config());
        runner.edit_menu_key(key, delta).unwrap();
        runner.messages_without_snapshot().unwrap();
        device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 3, "y": 2 }),
        );
        assert!(
            runner.live_keys.is_empty(),
            "{key}: the preview is left behind"
        );
    }
}
