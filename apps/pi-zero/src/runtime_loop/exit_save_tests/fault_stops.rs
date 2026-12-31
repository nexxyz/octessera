//! The stop that follows a runtime fault saves nothing itself: the edit stays owed to the one
//! autosave, so it is neither lost nor written twice.
use super::*;
use playback_runtime::{RuntimeErrorCode, RuntimeErrorDomain, RuntimeErrorFacts, RuntimeOperation};

fn saved(path: &std::path::Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn save_for_exit(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
) {
    crate::host_power_lifecycle::save_pending_persistence_for_exit(playback, runner, adapter);
}

fn stop_after_audio_fault(
    playback: &mut PlaybackRuntime,
    runner: &mut NativeRunner,
    adapter: &mut PiHostAdapter,
) {
    let error = RuntimeErrorFacts::new(
        RuntimeErrorDomain::Audio,
        RuntimeErrorCode::AudioThreadFailed,
        RuntimeOperation::AudioThread,
        Some("test fault".into()),
    );
    let output = playback.recover_from_facts(error, runner, adapter).unwrap();
    process_runtime_output(playback, runner, adapter, output).unwrap();
    assert!(playback
        .latched_errors()
        .iter()
        .all(|error| error.facts.operation != RuntimeOperation::StoreSaveDefault));
    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);
}

#[test]
fn a_fault_stop_leaves_the_edit_to_the_exit_save() {
    let EditedStore {
        root,
        default_path,
        edited,
        mut playback,
        mut runner,
        mut adapter,
    } = edited_store("octessera-fault-stop-before-exit-save");
    runner.make_deferred_work_due_now();
    std::thread::sleep(Duration::from_millis(2));

    stop_after_audio_fault(&mut playback, &mut runner, &mut adapter);
    assert!(!default_path.exists());

    save_for_exit(&mut playback, &mut runner, &mut adapter);
    assert_eq!(saved(&default_path), edited);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_fault_stop_after_the_exit_save_writes_nothing_again() {
    let EditedStore {
        root,
        default_path,
        edited,
        mut playback,
        mut runner,
        mut adapter,
    } = edited_store("octessera-fault-stop-after-exit-save");
    save_for_exit(&mut playback, &mut runner, &mut adapter);
    assert_eq!(saved(&default_path), edited);
    std::fs::remove_file(&default_path).unwrap();

    stop_after_audio_fault(&mut playback, &mut runner, &mut adapter);

    assert!(!default_path.exists());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn an_edit_a_fault_stop_left_behind_is_autosaved_once() {
    let EditedStore {
        root,
        default_path,
        edited,
        mut playback,
        mut runner,
        mut adapter,
    } = edited_store("octessera-fault-stop-autosave");
    stop_after_audio_fault(&mut playback, &mut runner, &mut adapter);

    let deadline = Instant::now() + crate::test_hang_guard::TEST_HANG_GUARD;
    while !default_path.exists() && Instant::now() < deadline {
        crate::runtime_dispatch::handle_deferred_host_work(
            &mut playback,
            &mut runner,
            &mut adapter,
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    crate::pi_store_test_support::wait_for_store_worker(&adapter.core.platform_service);
    assert_eq!(saved(&default_path), edited);
    crate::runtime_dispatch::handle_deferred_host_work(&mut playback, &mut runner, &mut adapter)
        .unwrap();
    std::fs::remove_file(&default_path).unwrap();

    save_for_exit(&mut playback, &mut runner, &mut adapter);
    assert!(!default_path.exists());
    let _ = std::fs::remove_dir_all(root);
}
