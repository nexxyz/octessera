//! A layer switch, a Play page or a grid assignment lets a held tile up at once on the layer that
//! took its press, as if the finger lifted; the finger-up after it ends nothing.

use super::key_model::keys_layers;
use super::*;

fn input(runner: &mut NativeRunner, inputs: &[Value]) -> Vec<String> {
    inputs
        .iter()
        .flat_map(|input| words(&device_input(runner, input.clone()), false))
        .collect()
}

fn grid(kind: &str, x: usize, y: usize) -> Value {
    json!({ "type": kind, "x": x, "y": y })
}

fn button(kind: &str, pressed: bool) -> Value {
    json!({ "type": kind, "pressed": pressed })
}

/// A tile held on Keys layer 1, its note on.
fn held_note() -> (NativeRunner, String) {
    let mut runner = keys_layers(true);
    let on = input(&mut runner, &[grid("grid_press", 2, 3)]);
    let [on] = &on[..] else { panic!("{on:?}") };
    (runner, on.replace('+', "-"))
}

fn assert_switch_ends_the_note(switch: &[Value], label: &str) -> NativeRunner {
    let (mut runner, off) = held_note();
    let batches = switch
        .iter()
        .map(|input| device_input(&mut runner, input.clone()))
        .collect::<Vec<_>>();
    let played = batches
        .iter()
        .flat_map(|batch| words(batch, false))
        .collect::<Vec<_>>();
    assert_eq!(played, [off], "{label}");
    assert_eq!(runner.held_keys.held_count(), 0, "{label}");
    // The batch that lets the tile go shows it let go: a snapshot follows its note-off.
    let batch = batches
        .iter()
        .find(|batch| !words(batch, false).is_empty())
        .unwrap();
    let last = |matches: fn(&RunnerMessage) -> bool| batch.iter().rposition(matches);
    assert!(
        last(|message| matches!(message, RunnerMessage::Snapshot { .. }))
            > last(|message| matches!(message, RunnerMessage::MusicalEvents { .. })),
        "{label}: {batch:?}"
    );
    let release = input(&mut runner, &[grid("grid_release", 2, 3)]);
    assert!(release.is_empty(), "{label}: {release:?}");
    runner
}

#[test]
fn a_layer_switch_ends_a_held_keys_note_and_its_finger_up_ends_nothing() {
    let runner = assert_switch_ends_the_note(
        &[
            button("button_fn", true),
            grid("grid_press", 0, display_layer_index_from_y(1)),
            grid("grid_release", 0, display_layer_index_from_y(1)),
            button("button_fn", false),
        ],
        "Fn layer select",
    );
    assert_eq!(runner.active_layer_index, 1);
    assert!(!runner.layers[0].engine.model().unwrap().tiles[platform_core::grid_index(2, 3)]);
}

#[test]
fn a_play_page_opened_over_a_held_tile_ends_its_note_at_once() {
    let technical = [
        button("button_fn", true),
        grid("grid_press", GRID_WIDTH - 1, 0),
        grid("grid_release", GRID_WIDTH - 1, 0),
        button("button_fn", false),
    ];
    let musical = [
        button("button_combined_modifier", true),
        grid("grid_press", GRID_WIDTH - 1, 0),
        grid("grid_release", GRID_WIDTH - 1, 0),
        button("button_combined_modifier", false),
    ];
    for (switch, label) in [(&technical, "technical"), (&musical, "musical")] {
        let runner = assert_switch_ends_the_note(switch, label);
        assert_ne!(runner.active_play_mode, ActivePlayMode::None, "{label}");
    }
}

#[test]
fn a_grid_assignment_entered_over_a_held_tile_ends_its_note_at_once() {
    let (mut runner, off) = held_note();
    assert!(runner
        .menu
        .focus_item_key("layers.0.link.triggerProbability.map"));
    let enter = input(
        &mut runner,
        &[json!({ "type": "encoder_press", "id": "main" })],
    );
    assert!(runner.grid_assign.is_some());
    assert_eq!(enter, [off]);
    assert!(input(&mut runner, &[grid("grid_release", 2, 3)]).is_empty());
}

/// A patch load that picks another layer, from the default store as from a preset, lets the held
/// tile go with it, so its finger-up ends nothing.
#[test]
fn a_patch_load_that_switches_layers_lets_the_held_tile_go() {
    for default in [true, false] {
        let (mut runner, _) = held_note();
        let payload = runner.config_payload();
        let mut patch = if default {
            split_local_system_patch_documents(&payload).unwrap().patch
        } else {
            portable_patch_payload_for_save(&payload).unwrap()
        };
        patch["runtimeConfig"]["activeLayerIndex"] = json!(1);
        let result = if default {
            RuntimeStoreResult::LoadDefaultResult {
                payload: Some(patch),
            }
        } else {
            RuntimeStoreResult::LoadPresetResult {
                name: "Other layer".into(),
                payload: Some(patch),
            }
        };
        runner.send(HostMessage::RuntimeResult { result }).unwrap();
        assert_eq!(runner.active_layer_index, 1, "default {default}");
        assert_eq!(
            runner.display.ui.grid_taken,
            [[false; GRID_WIDTH * GRID_HEIGHT]; LAYER_COUNT],
            "default {default}"
        );
        let release = input(&mut runner, &[grid("grid_release", 2, 3)]);
        assert!(release.is_empty(), "default {default}: {release:?}");
    }
}

#[test]
fn a_held_tile_with_no_switch_ends_its_note_on_its_finger_up() {
    let (mut runner, off) = held_note();
    assert!(input(&mut runner, &[button("button_shift", true)]).is_empty());
    assert_eq!(input(&mut runner, &[grid("grid_release", 2, 3)]), [off]);
    assert_eq!(runner.held_keys.held_count(), 0);
}
