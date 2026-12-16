use super::*;

fn saved_configs() -> [(&'static str, Value); 3] {
    [
        ("desktop default", crate::desktop_default_config()),
        ("pi default", crate::pi_default_config()),
        (
            "desktop e2e scenario_patch.json",
            serde_json::from_str(include_str!(
                "../../../../../apps/desktop/src-tauri/tests/e2e/fixtures/scenario_patch.json"
            ))
            .unwrap(),
        ),
    ]
}

#[test]
fn fx_bus_slots_save_exactly_as_loaded() {
    for (name, payload) in saved_configs() {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.apply_config_payload(payload.clone()).unwrap();
        let saved = runner.config_payload();
        let mut loaded = payload.clone();
        crate::native_runner::typed_slot_documents::fill_type_blocks(&mut loaded);
        assert_eq!(
            saved["runtimeConfig"]["mixer"]["buses"], loaded["runtimeConfig"]["mixer"]["buses"],
            "{name}"
        );

        let mut reloaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        reloaded.apply_config_payload(saved.clone()).unwrap();
        assert_eq!(reloaded.config_payload(), saved, "{name}");
    }
}
