//! A System edit between a save's request and its result moves the shared config revision on
//! without touching the patch: the save still counts as saving the patch as it stands.
use super::*;
use std::sync::Arc;

fn edit_master_volume(
    runner: &mut NativeRunner,
    runtime: &mut PlaybackRuntime,
    host: &mut FakeHost,
) {
    runner.menu.rebuild(runner.menu_config());
    assert!(runner.menu.focus_item_key("masterVolume"));
    let revision = runner.config_revision;
    let _ = press(runner, runtime, host);
    let _ = turn(runner, runtime, host);
    let _ = press(runner, runtime, host);
    assert!(
        runner.config_revision > revision,
        "the Master Vol edit moved no revision"
    );
}

fn toast(runner: &NativeRunner) -> Option<&str> {
    runner
        .display
        .toast
        .as_ref()
        .map(|toast| toast.message.as_str())
}

#[test]
fn a_preset_saved_across_a_system_edit_leaves_the_patch_clean_and_says_saved() {
    let (mut runner, mut runtime, mut host, request) = prepare_native_save();
    runner.auto_save_default = false;
    assert!(runner.attach_native_preset_catalog(
        request.request_id(),
        request.revision(),
        vec!["Other".into(), "Source".into(), "Target".into()],
    ));
    edit_master_volume(&mut runner, &mut runtime, &mut host);

    runtime
        .dispatch_host_message_music_first(
            save_result(request.request_id(), request.revision(), "Target"),
            &mut runner,
            &mut host,
        )
        .unwrap();

    assert!(!runner.config_dirty);
    assert_eq!(toast(&runner), Some("Saved Target"));
}

#[test]
fn a_default_save_across_a_system_edit_says_saved() {
    let mut runner = playing_default();
    let mut runtime = PlaybackRuntime::new(RuntimeConfig::default());
    let mut host = FakeHost::default();
    runner.mark_config_dirty();
    let revision = runner.config_revision;
    let payload = Arc::new(
        super::super::super::portable_patch_payload_for_save(&runner.config_payload()).unwrap(),
    );
    assert!(runner.register_native_default_write("native-default", revision, false));
    assert!(runner.attach_native_default_write_payload("native-default", revision, payload));
    edit_master_volume(&mut runner, &mut runtime, &mut host);

    let result = RuntimeStoreResult::SaveDefaultResult {
        ok: true,
        is_auto: Some(false),
    };
    runtime
        .dispatch_host_message_music_first(
            identified("native-default", revision, result),
            &mut runner,
            &mut host,
        )
        .unwrap();

    assert!(!runner.config_dirty);
    assert!(
        toast(&runner).is_some_and(|toast| toast.contains("Saved")),
        "{:?}",
        toast(&runner)
    );
}
