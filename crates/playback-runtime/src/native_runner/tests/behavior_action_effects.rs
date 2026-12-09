use super::in_place_menu_actions::press_key;
use super::*;
use platform_core::{BehaviorConfigItemType, BehaviorRenderModel};

const TAPS: [(usize, usize); 4] = [(1, 1), (2, 1), (3, 2), (5, 5)];
const STEPS: usize = 8;

/// Layer 1 seeded, running `behavior` after the same taps and one bar. Life spawns Count random
/// cells on Spawn Random, and its Count starts at 0, so Life starts at Count 3.
fn tapped_runner(behavior: &str) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[0].seeded = true;
    select_behavior(&mut runner, behavior);
    if behavior == "life" {
        runner
            .apply_layer_behavior_config_deltas(0, &[("randomCellsPerTick".into(), json!(3))])
            .unwrap();
    }
    runner.transport.transport = RuntimeTransportState::Playing;
    for (x, y) in TAPS {
        grid_tap(&mut runner, x, y);
    }
    internal_pulses(&mut runner, 96);
    runner
}

fn layer_view(runner: &NativeRunner) -> (BehaviorRenderModel, Value) {
    let engine = &runner.layers[0].engine;
    (engine.model().unwrap(), engine.serialized_state().unwrap())
}

/// What layer 1 shows and saves right after `action_row` is pressed, or not, and at each step after.
fn run(behavior: &str, action_row: Option<&str>) -> Vec<(BehaviorRenderModel, Value)> {
    let mut runner = tapped_runner(behavior);
    if let Some(key) = action_row {
        press_key(&mut runner, key);
        if runner.display.confirm_dialog.is_some() {
            confirm_current_dialog(&mut runner);
        }
    }
    let mut views = vec![layer_view(&runner)];
    for _ in 0..STEPS {
        internal_pulses(&mut runner, 12);
        views.push(layer_view(&runner));
    }
    views
}

fn registered_actions(behavior: &str) -> Vec<String> {
    let behavior = platform_core::get_native_behavior(behavior).unwrap();
    let state = behavior.init(Value::Null).unwrap();
    behavior
        .config_menu(&state)
        .unwrap()
        .unwrap_or_default()
        .into_iter()
        .filter(|item| item.item_type == BehaviorConfigItemType::Action)
        .map(|item| item.key)
        .collect()
}

#[test]
fn every_behavior_action_pressed_in_the_build_menu_changes_what_its_layer_plays() {
    let mut covered = 0;
    let mut idle = Vec::new();
    for behavior in platform_core::list_native_behavior_ids() {
        let unpressed = run(behavior, None);
        assert_eq!(
            run(behavior, None),
            unpressed,
            "{behavior} is not deterministic"
        );
        for action in registered_actions(behavior) {
            let row = format!("layers.0.build.behaviorConfig.{action}");
            if run(behavior, Some(&row)) == unpressed {
                idle.push(format!("{behavior} {action}"));
            }
            covered += 1;
        }
    }
    assert!(covered > 50, "{covered} actions");
    assert!(idle.is_empty(), "actions that change nothing: {idle:#?}");
}
