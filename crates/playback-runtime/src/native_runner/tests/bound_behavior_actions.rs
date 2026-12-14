use super::audio_restart_persistence::{press, turn};
use super::in_place_menu_actions::press_key;
use super::*;

pub(super) const L5: usize = 4;

pub(super) fn select_layer(runner: &mut NativeRunner, layer: usize) {
    held(runner, "button_fn", |runner| grid_tap(runner, 0, layer));
    assert_eq!(runner.active_layer_index, layer);
}

fn toast(runner: &NativeRunner) -> String {
    runner.display.toast.as_ref().unwrap().message.clone()
}

fn select_behavior(runner: &mut NativeRunner, behavior: &str) {
    runner
        .execute_menu_action(NativeMenuAction::SelectBehavior(behavior.into()))
        .unwrap();
}

fn l5_stars(runner: &NativeRunner) -> usize {
    runner.layers[L5]
        .engine
        .model()
        .unwrap()
        .tiles
        .iter()
        .filter(|tile| **tile)
        .count()
}

/// L5 runs twinkle with no stars; Aux 1 Clk and the Faders tile (7, 7) are bound on L5 to Reseed
/// Stars, S+ on the tile to Clear. L1 is the active layer again afterwards.
fn bound_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    select_layer(&mut runner, L5);
    select_behavior(&mut runner, "twinkle");
    runner
        .execute_menu_action(NativeMenuAction::BehaviorAction("clearStars".into()))
        .unwrap();
    runner.rebuild_menu();
    press_key(&mut runner, "aux1.click.behavior.reseedStars");
    assert!(runner
        .menu
        .set_number_value_for_key("play.faders.actionCols", 1));
    runner
        .apply_or_schedule_menu_key("play.faders.actionCols")
        .unwrap();
    assert!(runner
        .menu
        .set_enum_value_for_key("play.faders.tile.type", "action"));
    runner
        .apply_or_schedule_menu_key("play.faders.tile.type")
        .unwrap();
    press_key(&mut runner, "play.faders.tile.action.behavior.reseedStars");
    press_key(
        &mut runner,
        "play.faders.tile.shiftAction.behavior.clearStars",
    );
    press_key(&mut runner, "play.faders.tile.map");
    grid_tap(&mut runner, 7, 7);
    assert_eq!(toast(&runner), "Assigned");
    select_layer(&mut runner, 0);
    assert_eq!(l5_stars(&runner), 0);
    runner
}

#[test]
fn bound_behavior_clicks_run_on_their_own_layer_whichever_is_active() {
    let mut runner = bound_runner();
    held(&mut runner, "button_fn", |runner| grid_tap(runner, 7, 5));
    assert_eq!(
        runner.active_play_mode,
        ActivePlayMode::Page(PlayMode::Faders)
    );

    grid_tap(&mut runner, 7, 7);
    assert_eq!(toast(&runner), "Tile: L5 Reset");
    assert!(
        l5_stars(&runner) > 0,
        "the tile reseeds L5 while L1 is active"
    );
    assert_eq!(runner.active_layer_index, 0);

    held(&mut runner, "button_shift", |runner| grid_tap(runner, 7, 7));
    assert_eq!(toast(&runner), "S+Tile: L5 Clear");
    assert_eq!(l5_stars(&runner), 0);

    device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux1" }),
    );
    assert_eq!(toast(&runner), "L5 Reset");
    assert!(l5_stars(&runner) > 0, "Aux 1 reseeds L5 while L1 is active");

    let payload = runner.patch_payload().unwrap();
    let saved = json!({ "kind": "behavior_action", "actionType": "reseedStars", "layer": 4 });
    assert_eq!(
        payload["runtimeConfig"]["auxBindings"]["aux1"]["pressAction"],
        saved
    );
    assert_eq!(
        payload["runtimeConfig"]["faders"]["tiles"][0]["action"],
        saved
    );
    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded
        .apply_patch_payload_preserving_device(payload.clone())
        .unwrap();
    assert_eq!(loaded.patch_payload().unwrap(), payload);
}

#[test]
fn a_bound_click_whose_layer_changed_behavior_is_not_active() {
    let mut runner = bound_runner();
    select_layer(&mut runner, L5);
    select_behavior(&mut runner, "life");
    select_layer(&mut runner, 0);
    let before = runner.patch_payload().unwrap()["runtimeConfig"]["layers"][L5].clone();

    held(&mut runner, "button_fn", |runner| grid_tap(runner, 7, 5));
    grid_tap(&mut runner, 7, 7);
    assert_eq!(toast(&runner), "Tile: L5 Reset not active");
    device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "aux1" }),
    );
    assert_eq!(toast(&runner), "L5 Reset not active");
    assert_eq!(
        runner.patch_payload().unwrap()["runtimeConfig"]["layers"][L5],
        before
    );
    assert!(
        runner.aux_bindings[0].is_some(),
        "the binding stays for later"
    );
}

#[test]
fn a_saved_behavior_click_without_its_layer_is_rejected() {
    let runner = bound_runner();
    let mut payload = runner.config_payload();
    validate_config_payload(&payload).unwrap();
    payload["runtimeConfig"]["faders"]["tiles"][0]["action"]
        .as_object_mut()
        .unwrap()
        .remove("layer");
    let error = validate_config_payload(&payload).unwrap_err();
    assert!(error.contains("action.layer is required"), "{error}");
}

/// The picker whose list holds the row with `key`.
fn picker_holding<'a>(
    node: &'a crate::native_menu::NativeMenuItem,
    key: &str,
) -> Option<&'a crate::native_menu::NativeMenuItem> {
    if node
        .children
        .iter()
        .any(|row| row.key.as_deref() == Some(key))
    {
        return Some(node);
    }
    node.children
        .iter()
        .find_map(|child| picker_holding(child, key))
}

/// The label of the picker whose list holds the row with `key`.
fn picker_label(node: &crate::native_menu::NativeMenuItem, key: &str) -> Option<String> {
    picker_holding(node, key).map(|picker| picker.label.clone())
}

#[test]
fn factory_aux_3_clicks_name_their_layer_5_behavior_actions() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(native_factory_payload())
        .unwrap();
    runner
        .menu
        .open_labels(&["Link", "Mappings", "Aux Mappings", "Aux 3"]);
    let snapshot = turn(&mut runner, 0);
    let rows = snapshot_from(&snapshot)["display"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["label"].as_str().unwrap().to_owned(),
                row["value"].as_str().unwrap().to_owned(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(rows[1], ("Click".into(), "Reset".into()));
    assert_eq!(rows[3], ("S+Click".into(), "Clear".into()));
}

#[test]
fn click_pickers_keep_naming_actions_bound_on_another_layer_when_picked_again() {
    let mut runner = bound_runner();
    select_layer(&mut runner, L5);
    press_key(&mut runner, "shift_aux1.click.behavior.clearStars");
    select_layer(&mut runner, 0);
    runner.rebuild_menu();
    for key in [
        "aux1.click.current",
        "shift_aux1.click.current",
        "play.faders.tile.action.current",
        "play.faders.tile.shiftAction.current",
    ] {
        press_key(&mut runner, key);
    }
    let label = |key| picker_label(&runner.menu.root, key).unwrap();
    assert_eq!(label("aux1.click.current"), "Click: Reset");
    assert_eq!(label("shift_aux1.click.current"), "S+Click: Clear");
    assert_eq!(label("play.faders.tile.action.current"), "Action: Reset");
    assert_eq!(
        label("play.faders.tile.shiftAction.current"),
        "S+Action: Clear"
    );
}

/// The click pickers of Aux 1 Click, Aux 1 S+Click and the Tile Map Action and S+Action.
const CLICK_PICKER_ROOTS: [&str; 4] = [
    "aux1.click",
    "shift_aux1.click",
    "play.faders.tile.action",
    "play.faders.tile.shiftAction",
];
pub(super) const L2: usize = 1;

/// L1 runs life, L2 no behavior and L5 twinkle; the Tile Map shows its Action pickers. The menu
/// was rebuilt on L5, which stays active.
pub(super) fn twinkle_l5_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(runner
        .menu
        .set_enum_value_for_key("play.faders.tile.type", "action"));
    runner
        .apply_or_schedule_menu_key("play.faders.tile.type")
        .unwrap();
    select_layer(&mut runner, L2);
    select_behavior(&mut runner, "none");
    select_layer(&mut runner, L5);
    select_behavior(&mut runner, "twinkle");
    runner.rebuild_menu();
    runner
}

fn behavior_group_shown(runner: &NativeRunner, root: &str) -> bool {
    picker_holding(&runner.menu.root, &format!("{root}.none"))
        .unwrap()
        .children
        .iter()
        .any(|item| item.label == "Behavior")
}

fn row_shown(runner: &NativeRunner, key: &str) -> bool {
    runner.menu.item_for_key(key).is_some()
}

fn action_on(layer_index: usize, action_type: &str) -> Option<NativeMenuAction> {
    Some(NativeMenuAction::LayerBehaviorAction {
        layer_index,
        action_type: action_type.into(),
    })
}

fn aux1_click(runner: &NativeRunner) -> Option<NativeMenuAction> {
    runner.aux_bindings[0]
        .as_ref()
        .unwrap()
        .press_action
        .clone()
}

#[test]
fn aux_click_pickers_offer_the_active_layers_behavior_actions_after_a_layer_switch() {
    let mut runner = twinkle_l5_runner();
    let rebuilds = runner.menu.rebuild_count;

    select_layer(&mut runner, 0);
    assert!(!row_shown(&runner, "aux1.click.behavior.reseedStars"));
    press_key(&mut runner, "aux1.click.behavior.spawnRandom");
    assert_eq!(aux1_click(&runner), action_on(0, "spawnRandom"));

    select_layer(&mut runner, L2);
    for root in &CLICK_PICKER_ROOTS[..2] {
        assert!(!behavior_group_shown(&runner, root), "{root}");
    }

    select_layer(&mut runner, L5);
    press_key(&mut runner, "aux1.click.behavior.reseedStars");
    assert_eq!(aux1_click(&runner), action_on(L5, "reseedStars"));
    press_key(&mut runner, "shift_aux1.click.behavior.clearStars");
    assert_eq!(
        runner.shift_aux_bindings[0].as_ref().unwrap().press_action,
        action_on(L5, "clearStars")
    );

    select_layer(&mut runner, 0);
    let label = |key| picker_label(&runner.menu.root, key).unwrap();
    assert_eq!(label("aux1.click.current"), "Click: Reset");
    assert_eq!(label("shift_aux1.click.current"), "S+Click: Clear");
    assert_eq!(runner.menu.rebuild_count, rebuilds);
}

#[test]
fn tile_map_action_pickers_offer_the_active_layers_behavior_actions_after_a_layer_switch() {
    let mut runner = twinkle_l5_runner();
    let rebuilds = runner.menu.rebuild_count;

    select_layer(&mut runner, 0);
    assert!(!row_shown(
        &runner,
        "play.faders.tile.action.behavior.reseedStars"
    ));
    press_key(&mut runner, "play.faders.tile.action.behavior.spawnRandom");
    assert_eq!(runner.faders.draft.actions[0], action_on(0, "spawnRandom"));

    select_layer(&mut runner, L2);
    for root in &CLICK_PICKER_ROOTS[2..] {
        assert!(!behavior_group_shown(&runner, root), "{root}");
    }

    select_layer(&mut runner, L5);
    press_key(&mut runner, "play.faders.tile.action.behavior.reseedStars");
    assert_eq!(runner.faders.draft.actions[0], action_on(L5, "reseedStars"));
    assert_eq!(runner.menu.rebuild_count, rebuilds);
}

#[test]
fn click_pickers_offer_actions_of_a_behavior_picked_on_the_active_layer() {
    let mut runner = twinkle_l5_runner();
    select_layer(&mut runner, L2);
    let rebuilds = runner.menu.rebuild_count;

    select_behavior(&mut runner, "twinkle");
    for root in CLICK_PICKER_ROOTS {
        assert!(behavior_group_shown(&runner, root), "{root}");
    }
    press_key(&mut runner, "aux1.click.behavior.reseedStars");
    assert_eq!(aux1_click(&runner), action_on(L2, "reseedStars"));
    press_key(
        &mut runner,
        "play.faders.tile.shiftAction.behavior.clearStars",
    );
    assert_eq!(runner.faders.draft.actions[1], action_on(L2, "clearStars"));
    assert_eq!(runner.menu.rebuild_count, rebuilds);
}

fn shown_rows(runner: &mut NativeRunner) -> Vec<String> {
    let snapshot = turn(runner, 0);
    snapshot_from(&snapshot)["display"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["label"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn build_layer_groups_follow_a_fn_layer_switch_made_inside_build() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let rebuilds = runner.menu.rebuild_count;
    runner.menu.open_labels(&["Build", "L1: life"]);
    assert!(shown_rows(&mut runner).contains(&"Seed Random".into()));

    select_layer(&mut runner, L5);
    assert!(!shown_rows(&mut runner).contains(&"Seed Random".into()));
    runner
        .menu
        .open_labels(&["Build", "L1: life", "Beh.: life", "[Cellular]"]);
    runner.menu.select_label("twinkle");
    press(&mut runner);
    assert_eq!(runner.layers[0].behavior_id, "twinkle");
    assert_eq!(runner.layers[L5].behavior_id, "life");
    assert_eq!(runner.active_layer_index, L5);

    runner.menu.open_labels(&["Build", "L5: life"]);
    let l5_tiles = |runner: &NativeRunner| runner.layers[L5].engine.model().unwrap().tiles.clone();
    let before = l5_tiles(&runner);
    runner.menu.select_label("Add Glider");
    press(&mut runner);
    assert_ne!(l5_tiles(&runner), before);
    assert_eq!(runner.menu.rebuild_count, rebuilds);
}

#[test]
fn a_cursor_in_a_vanishing_behavior_group_returns_to_its_picker() {
    let mut runner = twinkle_l5_runner();
    select_layer(&mut runner, 0);
    for (action_key, picker_page) in [
        ("aux1.click.behavior.spawnRandom", "Aux 1"),
        ("play.faders.tile.action.behavior.spawnRandom", "Tile Map"),
    ] {
        assert!(runner.menu.focus_item_key(action_key), "{action_key}");
        select_layer(&mut runner, L2);
        let path = runner.menu.current_group_path();
        assert!(path.ends_with(picker_page), "{path}");
        select_layer(&mut runner, 0);
    }
}

#[test]
fn a_behavior_pick_names_click_bindings_it_drops_as_a_full_build_does() {
    let mut runner = bound_runner();
    select_layer(&mut runner, L5);
    select_behavior(&mut runner, "life");
    let labels = |runner: &NativeRunner| {
        ["aux1.click.none", "play.faders.tile.action.none"]
            .map(|key| picker_label(&runner.menu.root, key).unwrap())
    };
    let refreshed = labels(&runner);
    assert_eq!(refreshed, ["Click: assigned", "Action: assigned"]);
    runner.rebuild_menu();
    assert_eq!(labels(&runner), refreshed);
}

#[test]
fn a_build_row_stays_selected_across_fn_layer_switches() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.menu.open_labels(&["Build", "L1: life"]);
    select_layer(&mut runner, L5);
    runner.menu.select_label("Seeded");
    select_layer(&mut runner, 0);
    assert_eq!(runner.menu.current_key(), Some("layers.0.build.seeded"));
    select_layer(&mut runner, L5);
    assert_eq!(runner.menu.current_key(), Some("layers.0.build.seeded"));

    runner.menu.select_label("Beh.: life");
    select_layer(&mut runner, 0);
    assert_eq!(runner.menu.current_key(), Some("behaviorId"));
    assert_eq!(runner.menu.state.stack, [0, 0], "still in Build > L1");
}

#[test]
fn pressing_into_a_build_layer_group_switches_to_that_layer() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.menu.open_labels(&[]);
    runner.menu.select_label("Build");
    press(&mut runner);
    runner.menu.select_label("L5: life");
    press(&mut runner);
    assert_eq!(runner.active_layer_index, L5);
    let l5_rows = shown_rows(&mut runner);
    assert!(l5_rows.contains(&"Add Glider".into()), "{l5_rows:?}");

    runner.menu.back();
    runner.menu.select_label("L5: life");
    press(&mut runner);
    assert_eq!(shown_rows(&mut runner), l5_rows);

    runner.menu.back();
    runner.menu.select_label("L1: life");
    press(&mut runner);
    assert_eq!(runner.active_layer_index, 0);
    assert!(shown_rows(&mut runner).contains(&"Add Glider".into()));
    runner.menu.open_labels(&["Build", "L5: life"]);
    assert!(!shown_rows(&mut runner).contains(&"Add Glider".into()));
}

#[test]
fn a_picker_row_below_the_behavior_group_stays_selected_across_layer_switches() {
    let mut runner = twinkle_l5_runner();
    assert!(runner.menu.focus_item_key("aux1.click.sample.0"));
    select_layer(&mut runner, L2);
    assert_eq!(runner.menu.current_key(), Some("aux1.click.sample.0"));
    select_layer(&mut runner, 0);
    assert_eq!(runner.menu.current_key(), Some("aux1.click.sample.0"));
}

#[test]
fn a_build_action_row_the_switch_drops_returns_to_the_behavior_selector() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.menu.open_labels(&["Build", "L1: life"]);
    runner.menu.select_label("Add Glider");
    select_layer(&mut runner, L5);
    assert_eq!(runner.menu.current_key(), Some("layers.0.behaviorId"));
}

/// Reset starts the world over and keeps the layer's settings, including ones a loaded patch
/// holds only in the saved behavior state.
#[test]
fn build_reset_keeps_settings_held_only_in_the_behavior_state() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    select_behavior(&mut runner, "raindrops");
    let behavior = platform_core::get_native_behavior("raindrops").unwrap();
    runner
        .replace_layer_engine_with_config(
            0,
            behavior,
            json!({ "splashRadius": 6, "autoDropInterval": 5 }),
            None,
        )
        .unwrap();
    runner.set_layer_behavior_config(0, "raindrops", json!({}));

    runner
        .execute_menu_action(NativeMenuAction::ResetBehavior)
        .unwrap();

    let state = runner.serialized_state_for_layer(0).unwrap();
    assert_eq!(state["splashRadius"], 6);
    assert_eq!(state["autoDropInterval"], 5);
}
