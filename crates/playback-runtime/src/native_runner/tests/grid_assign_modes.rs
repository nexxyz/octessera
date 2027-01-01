use super::*;
use crate::native_menu::PlatformAction;
use std::time::Duration;

fn drum_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut payload = runner.config_payload();
    payload["runtimeConfig"]["instruments"][0]["type"] = json!("drum");
    payload["runtimeConfig"]["instruments"][1]["type"] = json!("midi_drum");
    payload["runtimeConfig"]["instruments"][2]["type"] = json!("sampler");
    runner.apply_config_payload(payload).unwrap();
    runner.display.oled_mode = NativeOledMode::Normal;
    runner.display.oled_splash_text.clear();
    runner.display.oled_splash_until = None;
    runner
}

fn enter(runner: &mut NativeRunner, action: PlatformAction) {
    runner
        .execute_menu_action(crate::native_menu::NativeMenuAction::PlatformEffect(action))
        .unwrap();
}

fn back(runner: &mut NativeRunner) {
    device_input(runner, json!({ "type": "button_a", "pressed": true }));
    device_input(runner, json!({ "type": "button_a", "pressed": false }));
}

fn clear_toast(runner: &mut NativeRunner) {
    runner.display.toast = None;
    runner.display.toast_expires_at = None;
}

fn hold_shift_past_the_hint_delay(runner: &mut NativeRunner) -> Option<String> {
    device_input(runner, json!({ "type": "button_shift", "pressed": true }));
    runner.test_advance_display_time(Duration::from_millis(1100));
    runner.capture_display_scene().unwrap();
    runner
        .display
        .toast
        .as_ref()
        .map(|toast| toast.message.clone())
}

#[test]
fn entering_an_assign_mode_replaces_the_previous_one() {
    let mut runner = drum_runner();
    runner.faders.action_cols = 2;
    let modes = [
        (
            PlatformAction::TriggerProbabilityAssign(2),
            GridAssign::TriggerProbability(2),
        ),
        (
            PlatformAction::DelayStampAssign(3),
            GridAssign::DelayStamp(3),
        ),
        (
            PlatformAction::ArpPatternAssign(4),
            GridAssign::ArpPattern(4),
        ),
        (
            PlatformAction::SampleAssign {
                instrument_slot: 2,
                sample_slot: 1,
            },
            GridAssign::Sample { slot: 2 },
        ),
        (
            PlatformAction::DrumAssign { slot: 0, voice: 4 },
            GridAssign::Drum { slot: 0 },
        ),
        (
            PlatformAction::MidiDrumAssign(1),
            GridAssign::MidiDrum { slot: 1 },
        ),
        (PlatformAction::FaderTileMap, GridAssign::FaderTiles),
    ];
    for (action, mode) in modes {
        let context = format!("{action:?}");
        enter(&mut runner, action);
        assert_eq!(runner.grid_assign, Some(mode), "{context}");
    }
    enter(&mut runner, PlatformAction::PlayFxMap);
    assert!(runner.grid_assign == Some(GridAssign::PlayFx));
    enter(
        &mut runner,
        PlatformAction::DrumAssign { slot: 0, voice: 1 },
    );
    assert_eq!(runner.grid_assign, Some(GridAssign::Drum { slot: 0 }));
}

#[test]
fn one_back_press_leaves_any_assign_mode_and_keeps_the_menu_where_it_was() {
    let mut runner = drum_runner();
    for action in [
        PlatformAction::TriggerProbabilityAssign(0),
        PlatformAction::DelayStampAssign(0),
        PlatformAction::ArpPatternAssign(0),
        PlatformAction::DrumAssign { slot: 0, voice: 2 },
        PlatformAction::MidiDrumAssign(1),
        PlatformAction::PlayFxMap,
        PlatformAction::FaderTileMap,
    ] {
        let context = format!("{action:?}");
        enter(
            &mut runner,
            PlatformAction::SampleAssign {
                instrument_slot: 2,
                sample_slot: 0,
            },
        );
        enter(&mut runner, action);
        let path = runner.menu.state.stack.clone();
        back(&mut runner);
        assert_eq!(runner.grid_assign, None, "{context}");
        assert_eq!(runner.menu.state.stack, path, "{context}");
    }
}

/// Assign FX or Tile Map > Assign run by an Aux click at the menu root keeps showing its page's
/// tiles once Main opens Build, whose own grid it covers.
#[test]
fn assign_fx_and_tile_map_assign_keep_their_grid_when_the_menu_leaves_play() {
    for (action, page_tile) in [
        (PlatformAction::PlayFxMap, (0, 0)),
        (PlatformAction::FaderTileMap, (0, 0)),
    ] {
        let mut runner = drum_runner();
        runner.faders.action_cols = 2;
        runner.play_fx_selected =
            literal_play_fx(json!({ "fxType": "stutter", "targetKey": "master", "params": {} }));
        runner.aux_bindings[0] = Some(NativeAuxBinding {
            turn_key: None,
            press_action: Some(NativeMenuAction::PlatformEffect(action.clone())),
        });
        assert!(runner.menu.state.stack.is_empty());
        runner.menu.state.cursor = 0;
        device_input(
            &mut runner,
            json!({ "type": "encoder_press", "id": "aux1" }),
        );
        let mode = runner.grid_assign.clone();
        assert!(mode.is_some(), "{action:?}");
        grid_tap(&mut runner, page_tile.0, page_tile.1);
        let page = led_tiles(&runner.snapshot().unwrap());

        device_input(
            &mut runner,
            json!({ "type": "encoder_press", "id": "main" }),
        );

        assert_eq!(runner.menu.state.stack.len(), 1, "Main opened Build");
        assert_eq!(runner.grid_assign, mode);
        assert_eq!(led_tiles(&runner.snapshot().unwrap()), page, "{action:?}");
        back(&mut runner);
        assert_eq!(runner.grid_assign, None);
        assert_ne!(led_tiles(&runner.snapshot().unwrap()), page, "{action:?}");
    }
}

#[test]
fn drum_assign_suppresses_the_shift_hint_until_back_leaves_it() {
    for action in [
        PlatformAction::DrumAssign { slot: 0, voice: 0 },
        PlatformAction::MidiDrumAssign(1),
    ] {
        let mut runner = drum_runner();
        enter(&mut runner, action.clone());
        clear_toast(&mut runner);
        assert_eq!(
            hold_shift_past_the_hint_delay(&mut runner),
            None,
            "{action:?}"
        );

        back(&mut runner);
        assert_eq!(runner.grid_assign, None, "{action:?}");
        device_input(
            &mut runner,
            json!({ "type": "button_shift", "pressed": false }),
        );
        clear_toast(&mut runner);
        assert_eq!(
            hold_shift_past_the_hint_delay(&mut runner).as_deref(),
            Some("Sh: assign/edit"),
            "{action:?}"
        );
    }
}

#[test]
fn an_open_play_page_suppresses_the_shift_hint() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(&mut runner, json!({ "type": "grid_press", "x": 7, "y": 0 }));
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 7, "y": 0 }),
    );
    device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    assert_eq!(runner.active_play_mode, ActivePlayMode::Page(PlayMode::Mix));
    clear_toast(&mut runner);
    assert_eq!(hold_shift_past_the_hint_delay(&mut runner), None);
    assert!(
        !runner.param_mod_overlay_ready(),
        "no param-mod lanes to assign on a Play page"
    );
}

/// Opening a Play page is navigation, as picking a layer is: it leaves the patch unchanged.
#[test]
fn opening_a_play_page_leaves_the_patch_unchanged() {
    for page in ["FX", "XY", "Faders", "Mix"] {
        let mut runner = drum_runner();
        runner.mark_config_clean();
        runner.menu.open_labels(&["Play"]);
        assert!(runner.menu.focus_current_group_label(page), "{page}");
        device_input(
            &mut runner,
            json!({ "type": "encoder_press", "id": "main" }),
        );
        assert_eq!(
            runner.active_play_mode,
            super::super::play_pages::ActivePlayMode::Page(runner.play_mode),
            "{page} opens"
        );
        assert!(!runner.config_dirty, "{page}");
    }
}

/// A Voice or Sample Slot turned while Assign runs is what the next tiles take, as a MIDI Drum's
/// Note turned while its Assign runs is.
#[test]
fn assign_stamps_the_voice_or_sample_slot_selected_now() {
    let mut runner = drum_runner();
    assert_eq!(runner.instruments[2].kind, InstrumentType::Sampler);

    let assign = format!("drum.assign.0.{}", runner.drum_selected_voices[0]);
    assert!(runner.menu.focus_item_key(&assign), "{assign}");
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    runner.edit_menu_key("instruments.0.drum.voice", 2).unwrap();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 1, "y": 1 }));
    let stamped = drum_block(&runner.instruments[0])["assignments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tile| tile["x"] == 1 && tile["y"] == 1)
        .cloned()
        .unwrap();
    assert_eq!(stamped["voice"], json!(runner.drum_selected_voices[0]));
    assert_eq!(runner.drum_selected_voices[0], 2);
    back(&mut runner);

    let assign = format!(
        "sample.assign.2.{}",
        runner.instruments[2].selected_sample_slot
    );
    assert!(runner.menu.focus_item_key(&assign), "{assign}");
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    runner
        .edit_menu_key("instruments.2.sample.selectedSlot", 3)
        .unwrap();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 2 }));
    let stamped = runner.instruments[2]
        .sample_assignments
        .iter()
        .find(|assignment| assignment.pad.tile() == (2, 2))
        .map(|assignment| assignment.voice);
    assert_eq!(runner.instruments[2].selected_sample_slot, 3);
    assert_eq!(stamped, Some(3));
}

/// A Sample Assign on an instrument that is not a Sampler enters no assign mode, as a Drum
/// Assign on a non-Drum does.
#[test]
fn sample_assign_on_a_non_sampler_does_nothing() {
    let mut runner = drum_runner();
    enter(
        &mut runner,
        PlatformAction::SampleAssign {
            instrument_slot: 3,
            sample_slot: 9,
        },
    );
    assert_eq!(runner.grid_assign, None);
    assert!(runner.display.toast.is_none());
}

/// Painting Trigger Prob. and Delay Stamps says what each press painted, on a tile, row or column.
#[test]
fn painting_probabilities_and_delay_stamps_shows_what_was_painted() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[0].link.trigger_probability_low_pct = 25;
    runner.layers[0].link.trigger_probability_high_pct = 75;
    let toast = |runner: &NativeRunner| runner.display.toast.as_ref().unwrap().message.clone();
    runner.grid_assign = Some(GridAssign::TriggerProbability(0));
    for text in ["0%", "25%", "75%", "100%"] {
        grid_tap(&mut runner, 3, 3);
        assert_eq!(toast(&runner), text);
    }
    held(&mut runner, "button_shift", |runner| grid_tap(runner, 3, 3));
    assert_eq!(toast(&runner), "row 0%");

    runner.grid_assign = Some(GridAssign::DelayStamp(0));
    for text in ["Stamp 1", "Stamp 2", "Stamp 3", "Stamp 4", "Cleared"] {
        grid_tap(&mut runner, 3, 3);
        assert_eq!(toast(&runner), text);
    }
    held(&mut runner, "button_shift", |runner| {
        held(runner, "button_fn", |runner| grid_tap(runner, 3, 3));
    });
    assert_eq!(toast(&runner), "col Stamp 1");
}
