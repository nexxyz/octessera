use super::restore_tests::{restore_request, restore_service};
use std::fs;

const RELEASED_0_9_1_BACKUP: &[u8] = include_bytes!(
    "../../../../crates/playback-runtime/tests/fixtures/user_data/v0.9.1/octessera-user-data.oct"
);

#[test]
fn a_backup_written_by_released_0_9_1_restores() {
    let (service, root) = restore_service("released-0.9.1");
    service.start().unwrap();
    let code = service.test_code().unwrap();
    assert_eq!(
        restore_request(&service, "POST", "/restore", &code, RELEASED_0_9_1_BACKUP).0,
        202
    );
    service.handle_physical_input(&serde_json::json!({"type":"encoder_press","id":"main"}));
    service.join_restore_worker();
    let status = restore_request(&service, "GET", "/restore/status", &code, &[]);
    let status_body = String::from_utf8(status.1).unwrap();
    assert!(status_body.contains("restored"), "{status_body}");
    service.store_write_barrier().acknowledge();
    let store = &service.inner.store_dir;
    let system = crate::platform_service::load_json(&store.join("system.json"))
        .unwrap()
        .unwrap();
    let default_patch =
        crate::platform_service::load_json(&crate::platform_service::default_patch_path(store))
            .unwrap()
            .unwrap();
    let composed =
        playback_runtime::compose_system_patch_documents(&system, &default_patch).unwrap();
    assert_eq!(composed["runtimeConfig"]["displayBrightness"], 8);
    assert_eq!(
        crate::platform_service::list_presets(store).unwrap(),
        vec!["Field Notes".to_string()]
    );
    assert_eq!(
        fs::read(service.inner.samples_dir.join("Tiny Kick.wav")).unwrap(),
        b"tiny kick"
    );
    service.stop();
    let _ = fs::remove_dir_all(root);
}
