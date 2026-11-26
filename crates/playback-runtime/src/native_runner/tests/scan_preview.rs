//! Note Preview on a scanning layer: the line, not the lit tile, holds a scan's notes, so a press
//! previews its tile until the finger lets go.

use super::super::play_pages::{play_page_at, PlayBank};
use super::key_model::words;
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
/// lets go without ending the line's note, which ends at the run's own Off.
#[test]
fn a_finger_up_leaves_the_lines_own_note_of_the_same_key() {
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
    assert!(words(&release, false).is_empty(), "{release:?}");
    assert!(step(&mut runner).is_empty());
    assert_eq!(step(&mut runner), [format!("-{note}")]);
    assert_eq!(runner.held_keys.held_count(), 0);
}

/// The same with On Delay 1: the line's strike of the run waits a step in the queue, and a
/// finger-up after the line reached the run still leaves its note alone.
#[test]
fn a_finger_up_leaves_the_lines_delayed_note_of_the_same_key() {
    let mut runner = scan_runner("hold", &[5, 6]);
    set_actions(&mut runner, 0, ON_OFF);
    runner.layers[0].link.note_preview = true;
    runner.layers[0].link.activate_timing.delay_steps = 1;
    runner.refresh_active_interpretation_profile();
    for _ in 0..4 {
        step(&mut runner);
    }
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 2 }));
    for _ in 0..3 {
        step(&mut runner);
    }
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 2 }),
    );
    assert!(words(&release, false).is_empty(), "{release:?}");
    assert_eq!(runner.held_keys.held_count(), 1);
}

/// A Hold Sampler under an Up Arp, with (5, 1) lit below the run on another sample: the Arp
/// strikes (5, 1) first and the run's tile, the previewed key on the same sample, one step later
/// from its queue; a finger-up after that leaves the line's tile sounding.
#[test]
fn a_finger_up_leaves_the_lines_arp_note_of_the_same_key() {
    let mut runner = stamped_pad_scan(InstrumentType::Sampler);
    let assignment = |x, y, sample_slot| NativeSampleAssignment {
        x,
        y,
        sample_slot,
        level: None,
        tune_semis: 0,
        tune_cents: 0,
    };
    runner.instruments[0].sample_assignments = vec![
        assignment(2, 2, 2),
        assignment(5, 2, 2),
        assignment(6, 2, 2),
        assignment(5, 1, 1),
    ];
    grid_tap(&mut runner, 5, 1);
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.sync_engine_runtime_config();
    for _ in 0..4 {
        scan_step(&mut runner);
    }
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 2 }));
    for _ in 0..3 {
        scan_step(&mut runner);
    }
    let held = runner.held_keys.held_count();
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 2 }),
    );
    assert_eq!(runner.held_keys.held_count(), held);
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

/// The same in mono lanes: the line's note on (5, 2) replaced the preview in its lane, so the
/// finger-up leaves the lane's note, the line's, sounding.
#[test]
fn a_mono_finger_up_leaves_the_lanes_line_note_on_another_pad() {
    let mut runner = stamped_pad_scan(InstrumentType::Sampler);
    runner.layers[0].link.scan_lanes = ScanLanes::Mono;
    for _ in 0..4 {
        scan_step(&mut runner);
    }
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 2 }));
    scan_step(&mut runner);
    scan_step(&mut runner);
    assert_eq!(runner.held_keys.held_count(), 1);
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
    runner
        .send(HostMessage::TransportPulseStep {
            pulses: runner.step_pulses_for_layer(0),
            source: SyncSource::Internal,
            at_ppqn_pulse: None,
            request_snapshot: Some(false),
        })
        .unwrap();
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

/// Picking another layer while the finger is down: letting go still ends the previewed note of
/// the layer that took the press.
#[test]
fn a_finger_up_after_a_layer_switch_ends_the_preview() {
    let (mut runner, off) = held_preview();
    fn_grid_tap(&mut runner, 0, display_layer_index_from_y(1));
    assert_eq!(runner.active_layer_index, 1);
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 3, "y": 2 }),
    );
    assert_eq!(words(&release, false), [off]);
    assert_eq!(runner.held_keys.held_count(), 0);
}

/// Opening a Play page while the finger is down: the page takes the release, and the previewed
/// note still ends.
#[test]
fn a_finger_up_on_an_opened_play_page_ends_the_preview() {
    let (mut runner, off) = held_preview();
    let row = (0..GRID_HEIGHT)
        .find(|row| play_page_at(PlayBank::Technical, *row).is_some())
        .unwrap();
    fn_grid_tap(&mut runner, GRID_WIDTH - 1, row);
    assert_ne!(runner.active_play_mode, ActivePlayMode::None);
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 3, "y": 2 }),
    );
    assert_eq!(words(&release, false), [off]);
    assert_eq!(runner.held_keys.held_count(), 0);
}

/// Opening Drum or MIDI Drum assign while the finger is down: the assign mode takes the
/// release, and the previewed note still ends.
#[test]
fn a_finger_up_in_drum_assign_ends_the_preview() {
    for kind in [InstrumentType::Drum, InstrumentType::MidiDrum] {
        let (mut runner, off) = held_preview();
        runner.instruments[1].kind = kind;
        if kind == InstrumentType::Drum {
            runner.enter_drum_assign(1, 0);
        } else {
            runner.enter_midi_drum_assign(1);
        }
        assert!(runner.grid_assign.is_some(), "{kind:?}");
        let release = device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 3, "y": 2 }),
        );
        assert_eq!(words(&release, false), std::slice::from_ref(&off));
        assert_eq!(runner.held_keys.held_count(), 0);
    }
}

/// Holds Fn and taps tile `x`, `y` through device input, as picking a layer or a Play page does.
fn fn_grid_tap(runner: &mut NativeRunner, x: usize, y: usize) {
    device_input(runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }));
    device_input(runner, json!({ "type": "grid_release", "x": x, "y": y }));
    device_input(runner, json!({ "type": "button_fn", "pressed": false }));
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

/// Turning Note Preview off while a finger is down drains the previewed note, and the finger-up
/// then ends nothing more.
#[test]
fn a_finger_up_after_note_preview_turned_off_plays_nothing() {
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
    let drained = words(&runner.messages_without_snapshot().unwrap(), false);
    assert_eq!(drained, [on[0].replace('+', "-")]);
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 3, "y": 2 }),
    );
    assert!(words(&release, false).is_empty(), "{release:?}");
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
