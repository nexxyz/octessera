use super::*;

mod captured_output;
mod default_patch_liveness;
mod device_driver;
mod factory_patch_configuration;
mod factory_patch_playback;
mod factory_patch_scenario;
mod help_scrollbar_scenario;
mod loaded_patch;
mod patch_load_scenario;
mod patch_load_stop_scenario;
mod picker_refresh_scenario;
mod preset_rename_scenario;
mod resync_scenario;
mod screen_sweep;
mod screen_sweep_checks;
mod screen_sweep_scenario;
mod switch_playback_scenario;
mod system_edit_exit_scenario;
mod visible_menu_driver;

#[test]
#[ignore = "heavy UI sweep; run explicitly/pre-push"]
fn every_walked_screen_fits_and_has_help() {
    screen_sweep_scenario::run();
}

#[test]
#[ignore = "heavy UI scenario; run explicitly/pre-push"]
pub(crate) fn factory_patch_ui_scenario() {
    factory_patch_scenario::run();
}

#[test]
pub(crate) fn factory_default_patch_plays_every_awake_layer_and_wakes_l5() {
    default_patch_liveness::run();
}

#[test]
pub(crate) fn external_resync_hardware_flow_preserves_grid_and_transport() {
    resync_scenario::run();
}

#[test]
pub(crate) fn structural_type_switches_preserve_playback_through_visible_menu() {
    switch_playback_scenario::run();
}

#[test]
pub(crate) fn changed_system_setting_saves_after_visible_main_edit_exit() {
    system_edit_exit_scenario::run();
}

#[test]
pub(crate) fn shared_pickers_follow_an_instrument_type_change_and_a_load() {
    picker_refresh_scenario::run();
}

#[test]
pub(crate) fn shared_pickers_follow_a_layer_behavior_change() {
    picker_refresh_scenario::run_behavior_change();
}

#[test]
pub(crate) fn rename_shows_new_name_after_a_pick_and_overwrites_on_confirm() {
    preset_rename_scenario::run();
}

#[test]
pub(crate) fn basic_help_shows_a_scrollbar_that_follows_the_encoder() {
    help_scrollbar_scenario::run();
}
