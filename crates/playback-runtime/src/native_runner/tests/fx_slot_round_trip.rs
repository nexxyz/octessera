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

/// The buses with each note-mode delay's `timeMs` dropped, since the runner derives it from
/// the tempo.
fn buses_without_derived_delay_time(config: &Value) -> Value {
    let mut buses = config["runtimeConfig"]["mixer"]["buses"].clone();
    for bus in buses.as_array_mut().unwrap() {
        for slot in ["slot1", "slot2", "slot3"] {
            let slot = &mut bus[slot];
            if slot["delay"]["timeMode"] == "note" {
                slot["delay"].as_object_mut().unwrap().remove("timeMs");
            }
        }
    }
    buses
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
            buses_without_derived_delay_time(&saved),
            buses_without_derived_delay_time(&loaded),
            "{name}"
        );

        let mut reloaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        reloaded.apply_config_payload(saved.clone()).unwrap();
        assert_eq!(reloaded.config_payload(), saved, "{name}");
    }
}
