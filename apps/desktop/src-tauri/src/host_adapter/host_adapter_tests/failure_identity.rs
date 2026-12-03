//! Store failures carry the request id and revision in their error facts, as on the boards.
use super::{temp_store_dir, test_adapter};
use crate::desktop_platform_service::{
    shape_service_result, DesktopPlatformServiceKind, DesktopPlatformServiceRequest,
};
use playback_runtime::{
    HostAdapter, HostMessage, RuntimeOperation, RuntimePlatformEffect, RuntimePlatformRequest,
    RuntimeStoreResult,
};
use serde_json::json;
use std::path::Path;

type FailureCase = (
    &'static str,
    fn(&Path),
    RuntimePlatformEffect,
    RuntimeOperation,
);

fn request(effect: RuntimePlatformEffect) -> RuntimePlatformRequest {
    RuntimePlatformRequest::new(effect, "failure-identity".into(), Some(5))
}

fn save_preset(name: &str) -> RuntimePlatformEffect {
    RuntimePlatformEffect::StoreSavePreset {
        name: name.into(),
        payload: json!({}),
        mode: None,
        revision: 0,
    }
}

fn assert_identified_failure(case: &str, messages: &[HostMessage], operation: RuntimeOperation) {
    let Some(HostMessage::RuntimeResult {
        result:
            RuntimeStoreResult::Identified {
                result,
                request_id,
                revision,
            },
    }) = messages.first()
    else {
        panic!("{case}: expected an identified result, got {messages:?}");
    };
    assert_eq!(
        (request_id.as_str(), *revision),
        ("failure-identity", Some(5)),
        "{case}"
    );
    let RuntimeStoreResult::RuntimeFailure { error } = result.as_ref() else {
        panic!("{case}: expected a runtime failure, got {result:?}");
    };
    assert_eq!(
        error.request_id.as_deref(),
        Some("failure-identity"),
        "{case}"
    );
    assert_eq!(error.revision, Some(5), "{case}");
    assert_eq!(error.operation, operation, "{case}");
}

#[test]
fn every_store_failure_carries_the_request_id_and_revision() {
    let cases: [FailureCase; 5] = [
        (
            "preset save refusal",
            |store| {
                std::fs::create_dir_all(store.join("presets/patches")).unwrap();
                std::fs::write(store.join("presets/patches/Song.json"), "{}").unwrap();
            },
            save_preset("Song"),
            RuntimeOperation::StoreSavePreset,
        ),
        (
            "preset rename refusal",
            |store| {
                std::fs::create_dir_all(store.join("presets/patches")).unwrap();
                std::fs::write(store.join("presets/patches/Foo.json"), "{}").unwrap();
                std::fs::write(store.join("presets/patches/bar.json"), "{}").unwrap();
            },
            RuntimePlatformEffect::StoreRenamePreset {
                from: "bar".into(),
                name: "Foo".into(),
                mode: None,
            },
            RuntimeOperation::StoreSavePreset,
        ),
        (
            "System load",
            |store| std::fs::write(store.join("system.json"), "not json").unwrap(),
            RuntimePlatformEffect::StoreLoadSystem,
            RuntimeOperation::StoreLoadSystem,
        ),
        (
            "System reset",
            |store| std::fs::create_dir(store.join("system.json")).unwrap(),
            RuntimePlatformEffect::StoreResetSystem,
            RuntimeOperation::StoreLoadSystem,
        ),
        (
            "Default load",
            |store| std::fs::write(store.join("default.patch.json"), "not json").unwrap(),
            RuntimePlatformEffect::StoreLoadDefault,
            RuntimeOperation::StoreLoadDefault,
        ),
    ];
    for (case, prepare, effect, operation) in cases {
        let (mut adapter, _) = test_adapter();
        let store = temp_store_dir("failure-identity");
        prepare(&store);
        adapter.store_dir = store.clone();
        let messages = adapter.handle_platform_effect(&request(effect)).unwrap();
        assert_identified_failure(case, &messages, operation);
        let _ = std::fs::remove_dir_all(store);
    }

    let store = temp_store_dir("failure-identity-system-save");
    std::fs::create_dir(store.join("system.json")).unwrap();
    let messages = shape_service_result(DesktopPlatformServiceRequest::new(
        request(RuntimePlatformEffect::StoreSaveSystem {
            payload: json!({ "new": true }),
        }),
        DesktopPlatformServiceKind::SaveSystem {
            store_dir: store.clone(),
            payload: json!({ "new": true }),
        },
    ));
    assert_identified_failure("System save", &messages, RuntimeOperation::StoreSaveSystem);
    let _ = std::fs::remove_dir_all(store);
}
