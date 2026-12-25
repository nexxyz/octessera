//! Drum, MIDI Drum, Note Mapping, trigger probability, Delay Stamp and Arp Pattern Assign, Drum
//! Preview and CC Learn, bound to an Aux click from its picker, run from the Play page as from
//! their own menu rows.

use super::grid_assign::GridAssign;
use super::in_place_menu_actions::press_key;
use super::tempo_modulation::{midi_runner, send_cc, set_menu_enum};
use super::*;
use crate::native_menu::PlatformAction;

const ENTRIES: [&str; 8] = [
    "drum_assign.0.2",
    "midi_drum_assign.1",
    "note_assign.1",
    "drum_preview.0.2",
    "cc_learn.1",
    "prob_assign.0",
    "delay_assign.1",
    "arp_assign.2",
];

/// Picks `entry` in Aux 1's Click picker, then leaves the menu for the Play page.
fn bind_aux1_click(runner: &mut NativeRunner, entry: &str) {
    press_key(runner, &format!("aux1.click.{entry}"));
    runner.menu.open_labels(&["Play"]);
}

/// Clicks Aux 1 and returns the messages and the toast it left.
fn click_aux1(runner: &mut NativeRunner) -> (Vec<RunnerMessage>, String) {
    let messages = device_input(runner, json!({ "type": "encoder_press", "id": "aux1" }));
    let toast = runner
        .display
        .toast
        .as_ref()
        .map(|toast| toast.message.clone())
        .unwrap_or_default();
    (messages, toast)
}

#[test]
fn click_pickers_offer_drum_preview_cc_learn_and_the_stamp_assigns() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    set_menu_enum(&mut runner, "play.faders.tile.type", "action");
    for root in ["aux1.click", "shift_aux2.click", "play.faders.tile.action"] {
        for entry in ENTRIES {
            let key = format!("{root}.{entry}");
            let item = runner.menu.item_for_key(&key);
            assert!(item.is_some(), "{key}");
        }
    }
    assert_eq!(
        runner
            .menu
            .item_for_key("aux1.click.prob_assign.0")
            .unwrap()
            .label,
        "L1 Prob. Assign"
    );
    assert_eq!(
        runner
            .menu
            .item_for_key("aux1.click.arp_assign.2")
            .unwrap()
            .label,
        "L3 Arp Assign"
    );
}

#[test]
fn a_bound_drum_preview_plays_its_voice_and_is_not_active_on_another_kind() {
    let mut runner = midi_runner();
    runner.instruments[0].kind = InstrumentType::Drum;
    runner.rebuild_menu();
    bind_aux1_click(&mut runner, "drum_preview.0.2");
    assert_eq!(
        runner.aux_bindings[0].as_ref().unwrap().press_action,
        Some(NativeMenuAction::PlatformEffect(
            PlatformAction::DrumPreview { slot: 0, voice: 2 }
        ))
    );
    let (messages, toast) = click_aux1(&mut runner);
    assert!(toast.contains("I1 V3 Preview"), "{toast}");
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PadEvents { events } if events.iter().filter_map(PadEvent::hit).any(|hit| hit.instrument_slot == 0 && hit.voice == 2)
    )));

    runner.instruments[0].kind = InstrumentType::Synth;
    let (_, toast) = click_aux1(&mut runner);
    assert!(toast.contains("not active"), "{toast}");
}

#[test]
fn a_bound_cc_learn_takes_the_next_cc_into_its_slot() {
    let mut runner = midi_runner();
    bind_aux1_click(&mut runner, "cc_learn.1");
    let (_, toast) = click_aux1(&mut runner);
    assert_eq!(toast, "CC2: send a CC");
    send_cc(&mut runner, 74, 10);
    assert_eq!(runner.midi_cc_mappings[1].cc, 74);
}

#[test]
fn bound_stamp_assigns_wait_for_a_tile_on_their_layer() {
    let mut runner = midi_runner();
    bind_aux1_click(&mut runner, "prob_assign.0");
    click_aux1(&mut runner);
    assert_eq!(runner.grid_assign, Some(GridAssign::TriggerProbability(0)));
    let before = runner.layers[0].trigger_probability_map;
    grid_tap(&mut runner, 3, 3);
    assert_ne!(runner.layers[0].trigger_probability_map, before);

    runner.grid_assign = None;
    bind_aux1_click(&mut runner, "delay_assign.1");
    click_aux1(&mut runner);
    assert_eq!(runner.grid_assign, Some(GridAssign::DelayStamp(1)));
    grid_tap(&mut runner, 2, 5);
    assert_eq!(
        runner.layers[1].link.delay_stamp_tiles[5 * GRID_WIDTH + 2],
        1
    );

    runner.grid_assign = None;
    bind_aux1_click(&mut runner, "arp_assign.2");
    let (_, toast) = click_aux1(&mut runner);
    assert_eq!(toast, "L3: press tiles to assign");
    assert_eq!(runner.grid_assign, Some(GridAssign::ArpPattern(2)));
    grid_tap(&mut runner, 4, 0);
    let step = runner.layers[2].link.arp.pattern.steps[4].unwrap();
    assert_eq!((step.degree, step.variant), (1, StepVariant::Note));
}

#[test]
fn bound_drum_midi_drum_and_note_assigns_wait_for_a_tile_and_are_not_active_on_another_kind() {
    let mut runner = midi_runner();
    runner.instruments[0].kind = InstrumentType::Drum;
    runner.instruments[1].kind = InstrumentType::MidiDrum;
    runner.rebuild_menu();

    bind_aux1_click(&mut runner, "drum_assign.0.2");
    click_aux1(&mut runner);
    assert_eq!(runner.grid_assign, Some(GridAssign::Drum { slot: 0 }));
    assert_eq!(
        runner.drum_selected_voices[0], 2,
        "the bound voice is selected"
    );
    runner.grid_assign = None;
    runner.instruments[0].kind = InstrumentType::Synth;
    let (_, toast) = click_aux1(&mut runner);
    assert!(toast.contains("not active"), "{toast}");
    assert_eq!(runner.grid_assign, None);

    bind_aux1_click(&mut runner, "midi_drum_assign.1");
    click_aux1(&mut runner);
    assert_eq!(runner.grid_assign, Some(GridAssign::MidiDrum { slot: 1 }));
    runner.grid_assign = None;
    runner.instruments[1].kind = InstrumentType::Synth;
    let (_, toast) = click_aux1(&mut runner);
    assert!(toast.contains("not active"), "{toast}");

    bind_aux1_click(&mut runner, "note_assign.1");
    let (_, toast) = click_aux1(&mut runner);
    assert_eq!(toast, "L2: press tiles to stamp");
    assert_eq!(runner.grid_assign, Some(GridAssign::NoteStamp(1)));
}
