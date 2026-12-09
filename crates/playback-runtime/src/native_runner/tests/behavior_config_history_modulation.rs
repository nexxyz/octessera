use super::audio_restart_persistence::{enter_edit, press, turn};
use super::bound_behavior_actions::select_layer;
use super::*;

/// The Pi default patch, whose L1 plays Life at Interval 1 and Step 0 and remembers Brain at
/// Step 5, with L1's Y Slot 1 holding Life's `field` between `min` and `max` once Play runs.
fn held_by_y_slot(field: &str, min: i64, max: i64) -> NativeRunner {
    let documents = split_system_patch_documents(&crate::pi_default_config()).unwrap();
    let mut patch = documents.patch;
    let build = &mut patch["runtimeConfig"]["layers"][0]["build"];
    assert_eq!(build["behaviorId"], "life");
    assert_eq!(
        build["behaviorConfigHistory"]["life"]["randomTickInterval"],
        1
    );
    assert_eq!(build["behaviorConfigHistory"]["life"]["spawnStep"], 0);
    build["behaviorConfigHistory"]["brain"] = json!({ "spawnStep": 5 });
    patch["runtimeConfig"]["layers"][0]["paramMods"]["y"][0] = json!({
        "key": format!("layers.0.build.behaviorConfig.{field}"),
        "label": field,
        "kind": "number",
        "min": 0,
        "max": 63,
        "step": 1,
        "userMin": min,
        "userMax": max
    });
    let mut runner = super::system_boot_load::booted_runner(
        super::system_boot_load::board_config(),
        documents.system,
        patch,
    );
    for pressed in [true, false] {
        device_input(
            &mut runner,
            json!({ "type": "button_s", "pressed": pressed }),
        );
    }
    for _ in 0..64 {
        internal_pulses(&mut runner, 6);
        if live(&runner, field) >= min {
            break;
        }
    }
    assert!(live(&runner, field) >= min, "the Y slot never applied");
    runner
}

fn live(runner: &NativeRunner, field: &str) -> i64 {
    runner.layers[0].behavior_config[field].as_i64().unwrap()
}

fn engine(runner: &NativeRunner, field: &str) -> Value {
    runner.layers[0].engine.serialized_state().unwrap()[field].clone()
}

fn saved_build(runner: &NativeRunner) -> Value {
    runner.config_payload()["runtimeConfig"]["layers"][0]["build"].clone()
}

#[test]
pub(crate) fn a_held_y_slot_on_the_interval_leaves_the_remembered_life_interval_at_its_base() {
    let mut runner = held_by_y_slot("randomTickInterval", 10, 20);

    let build = saved_build(&runner);
    assert_eq!(build["behaviorConfig"]["randomTickInterval"], 1);
    assert_eq!(
        build["behaviorConfigHistory"]["life"]["randomTickInterval"],
        1
    );

    select_behavior(&mut runner, "brain");
    select_behavior(&mut runner, "life");
    assert_eq!(live(&runner, "randomTickInterval"), 1);
    assert_eq!(engine(&runner, "randomTickInterval"), 1);
}

#[test]
pub(crate) fn a_layer_switch_keeps_the_held_interval_playing_and_the_base_remembered() {
    let key = "layers.0.build.behaviorConfig.randomTickInterval";
    let mut runner = held_by_y_slot("randomTickInterval", 10, 20);
    let held = live(&runner, "randomTickInterval");

    select_layer(&mut runner, 1);
    select_layer(&mut runner, 0);
    assert_eq!(live(&runner, "randomTickInterval"), held);
    assert_eq!(engine(&runner, "randomTickInterval"), held);
    assert_eq!(runner.menu.number_for_key(key), Some(held as i32));

    let cells = "layers.0.build.behaviorConfig.randomCellsPerTick";
    let cells_before = runner.menu.number_for_key(cells).unwrap();
    enter_edit(&mut runner, cells);
    turn(&mut runner, 1);
    press(&mut runner);
    assert_eq!(runner.menu.number_for_key(cells), Some(cells_before + 1));
    assert_eq!(engine(&runner, "randomTickInterval"), held);
    assert_eq!(
        saved_build(&runner)["behaviorConfigHistory"]["life"]["randomTickInterval"],
        1
    );
}

#[test]
pub(crate) fn a_behavior_switch_leaves_the_old_behaviors_held_base_out_of_the_new_one() {
    let mut runner = held_by_y_slot("spawnStep", 30, 63);

    select_behavior(&mut runner, "brain");

    let build = saved_build(&runner);
    assert_eq!(build["behaviorId"], "brain");
    assert_eq!(build["behaviorConfig"]["spawnStep"], 5);
    assert_eq!(build["behaviorConfigHistory"]["brain"]["spawnStep"], 5);
    assert_eq!(build["behaviorConfigHistory"]["life"]["spawnStep"], 0);
}
