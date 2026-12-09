use super::*;
use crate::RuntimePlatformRequest;

/// A runner started as the hosts start one: the stored System, then the default patch, each
/// answering its own request, then the first menu build.
pub(super) fn booted_runner(
    config: NativeRunnerConfig,
    system: Value,
    patch: Value,
) -> NativeRunner {
    let mut runner = NativeRunner::new_with_unbuilt_menu(config).unwrap();
    for (effect, id, result) in [
        (
            RuntimePlatformEffect::StoreLoadSystem,
            "boot-system",
            RuntimeStoreResult::LoadSystemResult {
                payload: Some(system),
            },
        ),
        (
            RuntimePlatformEffect::StoreLoadDefault,
            "boot-default",
            RuntimeStoreResult::LoadDefaultResult {
                payload: Some(patch),
            },
        ),
    ] {
        let request = RuntimePlatformRequest::new(effect, id.into(), None);
        runner.register_platform_request(&request);
        runner
            .send(HostMessage::RuntimeResult {
                result: result.with_identity(request.request_id, request.revision),
            })
            .unwrap();
    }
    runner.finish_startup_load();
    assert!(
        runner.display.runtime_error_presentation.is_none(),
        "the boot load was refused"
    );
    runner
}

pub(super) fn board_config() -> NativeRunnerConfig {
    NativeRunnerConfig {
        jack_audio_required: true,
        usb_data_role_available: true,
        audio_optimization_capacity_available: true,
        ..NativeRunnerConfig::default()
    }
}

#[test]
fn wifi_off_in_the_stored_system_stays_off_after_a_boot_load() {
    let documents = split_system_patch_documents(&crate::pi_default_config()).unwrap();
    let mut system = documents.system;
    system["runtimeConfig"]["wifi"]["enabled"] = json!(false);

    let runner = booted_runner(board_config(), system, documents.patch);

    assert!(!runner.wifi_enabled());
    assert_eq!(
        runner.menu.value_for_key("wifi.enabled").as_deref(),
        Some("false")
    );
}
