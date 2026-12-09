use super::audio_restart_persistence::back;
use super::bound_behavior_actions::{select_layer, twinkle_l5_runner, L2, L5};
use super::in_place_menu_actions::press_key;

#[test]
fn a_picker_group_row_stays_selected_when_a_layer_switch_drops_the_behavior_group() {
    let mut runner = twinkle_l5_runner();
    for group in ["Sample Assign", "Actions"] {
        assert!(runner.menu.focus_item_key("aux1.click.none"));
        runner.menu.select_label(group);
        select_layer(&mut runner, L2);
        assert_eq!(runner.menu.current_label(), Some(group));
        select_layer(&mut runner, L5);
        assert_eq!(runner.menu.current_label(), Some(group));
    }
}

#[test]
fn the_open_actions_group_stays_open_when_a_layer_switch_drops_the_behavior_group() {
    let mut runner = twinkle_l5_runner();
    assert!(runner.menu.focus_item_key("aux1.click.reset"));
    select_layer(&mut runner, L2);
    assert!(
        runner.menu.current_group_path().ends_with("Actions"),
        "{}",
        runner.menu.current_group_path()
    );
    assert_eq!(runner.menu.current_key(), Some("aux1.click.reset"));
    back(&mut runner);
    assert_eq!(runner.menu.current_label(), Some("Actions"));
}

#[test]
fn a_first_behavior_action_pick_keeps_the_cursor_on_the_picked_row() {
    let mut runner = twinkle_l5_runner();
    for key in [
        "aux1.click.behavior.reseedStars",
        "play.faders.tile.action.behavior.reseedStars",
    ] {
        let current = key.replace("behavior.reseedStars", "current");
        assert!(runner.menu.item_for_key(&current).is_none(), "{current}");
        press_key(&mut runner, key);
        assert!(runner.menu.item_for_key(&current).is_some(), "{current}");
        assert_eq!(runner.menu.current_key(), Some(key));
    }
}
