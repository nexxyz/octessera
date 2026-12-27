//! Clear Grid and Clear All Pages from the Build menu, an Aux click and a Faders tile.

use super::audio_restart_persistence::{back, press, turn};
use super::bound_behavior_actions::{select_layer, L5};
use super::in_place_menu_actions::{confirm_key, press_key};
use super::*;

const CLEAR_ALL: &str = "layers.0.build.sequencer.clearAllPages";

fn toast(runner: &NativeRunner) -> String {
    runner.display.toast.as_ref().unwrap().message.clone()
}

fn lit(runner: &NativeRunner, layer: usize) -> usize {
    let model = runner.layers[layer].engine.model().unwrap();
    model.tiles.iter().filter(|tile| **tile).count()
}

fn pages(runner: &NativeRunner, layer: usize) -> usize {
    let world = runner.layers[layer].engine.state().full_state().unwrap();
    world["pages"].as_array().map_or(0, Vec::len)
}

fn set(runner: &mut NativeRunner, layer: usize, key: &str, value: i32) {
    runner
        .apply_layer_behavior_config_deltas(layer, &[(key.into(), json!(value))])
        .unwrap();
}

/// Layer `layer` runs a Sequencer of 3x1 pages with a step on each, page 1 in view.
fn paged_runner(layer: usize) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    select_layer(&mut runner, layer);
    select_behavior(&mut runner, "sequencer");
    set(&mut runner, layer, "pagesX", 3);
    for page in [3, 2, 1] {
        set(&mut runner, layer, "pageX", page);
        grid_tap(&mut runner, page as usize, 4);
    }
    assert_eq!(pages(&runner, layer), 3);
    runner
}

fn clear_all_shown(runner: &mut NativeRunner) -> bool {
    runner.catch_up_menu();
    assert!(runner
        .menu
        .focus_item_key("layers.0.build.sequencer.clearGrid"));
    let rows = runner.menu.current_siblings();
    let shown = runner.menu.shown_build_rows().unwrap();
    shown
        .map(|row| rows[row].key.as_deref())
        .any(|key| key == Some(CLEAR_ALL))
}

/// The notes a cleared grid still sounds end on the layer's next step.
#[test]
fn clear_grid_ends_the_notes_it_was_sounding() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    select_behavior(&mut runner, "raindrops");
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.transport.transport = RuntimeTransportState::Playing;
    grid_tap(&mut runner, 3, 6);
    let step = runner.layer_step_rate_pulses(0);
    internal_pulses(&mut runner, step);
    assert!(runner.held_keys.held_count() > 0);
    set(&mut runner, 0, "autoDropInterval", 0);
    let settings = runner.behavior_setting_values(0);

    press_key(&mut runner, "layers.0.build.raindrops.clearGrid");
    assert_eq!(lit(&runner, 0), 0);
    assert_eq!(runner.behavior_setting_values(0), settings);
    internal_pulses(&mut runner, step);
    assert_eq!(runner.held_keys.held_count(), 0);
    assert_eq!(lit(&runner, 0), 0);
}

/// Retrig copies still waiting go with the tiles Clear Grid darkens, on an internal and a MIDI
/// slot: every note the layer started has ended once its next step played.
#[test]
fn clear_grid_leaves_no_note_of_a_retrigged_tile_sounding() {
    for midi in [false, true] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        select_behavior(&mut runner, "raindrops");
        let mut instrument = NativeInstrumentSlot::new(0);
        instrument.note_behavior = NoteBehavior::Hold;
        if midi {
            instrument.kind = InstrumentType::Midi;
            instrument.midi_enabled = true;
            instrument.midi_channel = 3;
            runner.test_set_midi_enabled(true);
        }
        runner.instruments[0] = instrument;
        set(&mut runner, 0, "autoDropInterval", 0);
        runner.layers[0].link.stamp_every_tile("1/4", 3);
        runner.layers[0].link.note_preview = false;
        runner.refresh_active_interpretation_profile();
        runner.transport.transport = RuntimeTransportState::Playing;
        grid_tap(&mut runner, 3, 6);
        let step = runner.layer_step_rate_pulses(0);
        let mut sounding = std::collections::BTreeSet::new();
        let mut played = 0;
        let mut follow = |messages: Vec<RunnerMessage>| {
            for event in routed_events(&messages, midi) {
                match event {
                    MusicalEvent::NoteOn { channel, .. }
                    | MusicalEvent::NoteOff { channel, .. }
                        if channel != if midi { 2 } else { 0 } => {}
                    MusicalEvent::NoteOn { channel, note, .. } => {
                        played += 1;
                        sounding.insert((channel, note));
                    }
                    MusicalEvent::NoteOff { channel, note } => {
                        sounding.remove(&(channel, note));
                    }
                    MusicalEvent::Cc { .. } => {}
                }
            }
            (played, sounding.len())
        };
        let mut before = (0, 0);
        for _ in 0..step + step / 2 {
            before = follow(internal_pulses(&mut runner, 1));
        }
        assert!(before.0 > 0 && before.1 > 0, "midi {midi}: {before:?}");
        assert!(!runner.delayed_link_events[0].is_empty(), "midi {midi}");

        runner.catch_up_menu();
        assert!(runner
            .menu
            .focus_item_key("layers.0.build.raindrops.clearGrid"));
        follow(press(&mut runner));
        let mut after = before;
        for _ in 0..3 * step {
            after = follow(internal_pulses(&mut runner, 1));
        }
        assert_eq!(after.1, 0, "midi {midi}: a note still sounds");
        assert_eq!(runner.held_keys.held_count(), 0, "midi {midi}");
    }
}

#[test]
fn a_sequencers_clear_grid_empties_the_page_in_view_without_asking() {
    let mut runner = paged_runner(0);
    press_key(&mut runner, "layers.0.build.sequencer.clearGrid");
    assert!(runner.display.confirm_dialog.is_none());
    assert_eq!(lit(&runner, 0), 0);
    assert_eq!(pages(&runner, 0), 2);
    set(&mut runner, 0, "pageX", 2);
    assert_eq!(lit(&runner, 0), 1);
}

#[test]
fn clear_all_pages_shows_with_more_than_one_page_and_asks_first() {
    let mut runner = paged_runner(0);
    set(&mut runner, 0, "pagesX", 2);
    assert!(clear_all_shown(&mut runner));
    press_key(&mut runner, CLEAR_ALL);
    let dialog = runner.display.confirm_dialog.as_ref().unwrap();
    assert_eq!(dialog.title, "Clear All Pages");
    assert!(dialog.lines.join(" ").contains("Pages outside the current"));
    back(&mut runner);
    assert_eq!(toast(&runner), "Canceled");
    assert_eq!(pages(&runner, 0), 3, "the page outside the canvas is kept");

    let marks = runner.fast_autosave_marks;
    confirm_key(&mut runner, CLEAR_ALL);
    assert_eq!(toast(&runner), "All pages cleared");
    assert!(runner.display.confirm_dialog.is_none());
    assert_eq!((pages(&runner, 0), lit(&runner, 0)), (0, 0));
    assert!(runner.fast_autosave_marks > marks);

    set(&mut runner, 0, "pagesX", 1);
    assert!(!clear_all_shown(&mut runner));
    set(&mut runner, 0, "pagesY", 2);
    assert!(clear_all_shown(&mut runner));
}

#[test]
fn a_bound_clear_all_pages_asks_and_clears_the_layer_it_was_bound_on() {
    let mut runner = paged_runner(L5);
    runner.rebuild_menu();
    press_key(&mut runner, "aux1.click.behavior.clearAllPages");
    select_layer(&mut runner, 0);
    let aux = |runner: &mut NativeRunner| {
        device_input(runner, json!({ "type": "encoder_press", "id": "aux1" }));
    };

    aux(&mut runner);
    assert!(runner.display.confirm_dialog.is_some());
    assert_eq!(pages(&runner, L5), 3);
    press(&mut runner);
    assert_eq!(pages(&runner, L5), 3, "Cancel is picked first");

    aux(&mut runner);
    turn(&mut runner, 1);
    press(&mut runner);
    assert_eq!(pages(&runner, L5), 0);
    assert_eq!(toast(&runner), "All pages cleared");

    set(&mut runner, L5, "pagesX", 1);
    aux(&mut runner);
    assert!(runner.display.confirm_dialog.is_none());
    assert_eq!(toast(&runner), "L5 Clear All Pages not active");
}
