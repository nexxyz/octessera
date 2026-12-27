//! Launch At: its menu row, pickers and saving, and what a save, a patch load and a behavior pick
//! do to paused and frozen layers.

use super::*;

const KEY: &str = "play.launch.launchAt";

#[test]
fn launch_at_is_saved_with_the_patch_and_loads_at_bar_from_an_older_store() {
    let mut runner = band();
    assert_eq!(runner.launch_at, Bar);
    set_launch_at(&mut runner, Beat);
    assert!(runner.pending.pending_autosave_payload_due_at.is_some());
    let mut payload = runner.config_payload();
    assert_eq!(payload["runtimeConfig"]["launchAt"], "beat");
    let patch = runner.patch_payload().unwrap();
    assert_eq!(patch["runtimeConfig"]["launchAt"], "beat");
    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded.apply_patch_payload_preserving_device(patch).unwrap();
    assert_eq!(loaded.launch_at, Beat);

    payload["runtimeConfig"]
        .as_object_mut()
        .unwrap()
        .remove("launchAt");
    let old = crate::native_runner::added_config_keys::with_added_keys(&payload);
    assert_eq!(old["runtimeConfig"]["launchAt"], "bar");
    runner.apply_config_payload(old).unwrap();
    assert_eq!(runner.launch_at, Bar);

    for bad in [json!("pass"), json!(1)] {
        let mut payload = runner.config_payload();
        payload["runtimeConfig"]["launchAt"] = bad;
        assert!(runner.apply_config_payload(payload).is_err());
    }
}

#[test]
fn the_launch_row_opens_its_group_and_launch_at_edits_from_the_device() {
    let mut runner = band();
    press_key(&mut runner, "play.page.launch");
    assert_eq!(runner.menu.current_key(), Some(KEY));
    assert_eq!(
        runner.active_play_mode,
        ActivePlayMode::Page(PlayMode::Launch)
    );
    super::super::audio_restart_persistence::enter_edit(&mut runner, KEY);
    super::super::audio_restart_persistence::turn(&mut runner, -1);
    assert_eq!(runner.launch_at, Beat);
    super::super::audio_restart_persistence::press(&mut runner);
    back(&mut runner);
    assert_eq!(runner.menu.current_key(), Some("play.page.launch"));
}

#[test]
fn a_mapped_control_moves_launch_at() {
    let mut runner = band();
    runner.test_set_midi_enabled(true);
    map_cc(&mut runner, 0, KEY);
    send_cc(&mut runner, 1, 0);
    assert_eq!(runner.launch_at, Step);
    send_cc(&mut runner, 1, 127);
    assert_eq!(runner.launch_at, Bar);
}

/// Paused and frozen are live state: no save holds them, a behavior pick keeps them and a patch
/// load clears them.
#[test]
fn paused_and_frozen_survive_a_pick_and_not_a_patch_load() {
    let mut runner = band();
    let before = runner.config_payload();
    tap(&mut runner, Pause, WORLD);
    tap(&mut runner, Freeze, WORLD);
    assert_eq!(runner.config_payload(), before);
    runner.select_layer_behavior(WORLD, "sequencer").unwrap();
    let state = runner.play_live.launch[WORLD];
    assert!(state.paused && state.frozen);

    press_play(&mut runner);
    run_to(&mut runner, 10);
    tap(&mut runner, Launch, SCAN);
    let patch = runner.patch_payload().unwrap();
    runner.apply_patch_payload_preserving_device(patch).unwrap();
    assert_eq!(runner.play_live.launch, NOTHING);
}
