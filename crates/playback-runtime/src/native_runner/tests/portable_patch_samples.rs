use super::*;
use crate::native_menu::PlatformAction;

fn sample_path_payload(path: &str) -> Value {
    let mut payload = crate::pi_default_config();
    payload["runtimeConfig"]["instruments"][1]["sample"]["slots"][0]["path"] = json!(path);
    payload
}

#[test]
pub(crate) fn sampler_assignments_use_explicit_portable_schema() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let patch = patch_with(
        &runner,
        json!({ "runtimeConfig": { "instruments": [{}, { "sample": { "assignments": [
            { "level": null, "sampleSlot": 3, "x": 2, "y": 4 }
        ] } }] } }),
    );
    runner
        .apply_patch_payload_preserving_device(patch.clone())
        .unwrap();
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["instruments"][1]["sample"]["assignments"][0],
        patch["runtimeConfig"]["instruments"][1]["sample"]["assignments"][0]
    );

    let mut invalid = patch;
    invalid["runtimeConfig"]["instruments"][1]["sample"]["assignments"][0]["futureField"] =
        json!(true);
    let error = NativeRunner::new(NativeRunnerConfig::default())
        .unwrap()
        .apply_patch_payload_preserving_device(invalid)
        .unwrap_err();
    assert_eq!(
        error,
        "patch has settings this version doesn't know: saved by a newer Octessera or by one before 0.9.7, or damaged"
    );
}

#[test]
pub(crate) fn portable_patches_accept_safe_relative_sample_paths() {
    for valid in [
        "samples/Drum/kick/Kick2.wav",
        "samples/Drum/kick/not-on-this-device.wav",
        "userdata/User Kit/custom.wav",
        "sd-card/octessera/samples/kick.wav",
        "Drums/kick.wav",
    ] {
        let payload = sample_path_payload(valid);
        assert!(portable_patch_bytes(&payload).is_ok(), "{valid}");
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner.apply_config_payload(payload).unwrap();
        runner
            .platform_effect_for_action(&PlatformAction::PresetSaveAs)
            .unwrap();
    }
}

#[test]
pub(crate) fn portable_patches_reject_unsafe_sample_paths() {
    for invalid in [
        r"samples\Drum\kick\Kick2.wav",
        "/samples/Drum/kick/Kick2.wav",
        "C:/samples/Drum/kick/Kick2.wav",
        "samples/../Drum/kick/Kick2.wav",
        "samples/Drum/kick/not-audio.mp3",
    ] {
        let payload = sample_path_payload(invalid);
        let error = portable_patch_bytes(&payload).unwrap_err();
        assert!(
            error.contains("$.runtimeConfig.instruments[1].sample.slots[0].path"),
            "{invalid}: {error}"
        );

        let mut validation_runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        validation_runner
            .apply_config_payload(crate::pi_default_config())
            .unwrap();
        let mut patch = validation_runner.patch_payload().unwrap();
        patch["runtimeConfig"]["instruments"][1]["sample"]["slots"][0]["path"] = json!(invalid);
        let error = prepare_patch_payload(patch, &validation_runner.config_payload()).unwrap_err();
        assert!(
            error.contains("$.runtimeConfig.instruments[1].sample.slots[0].path"),
            "{invalid}: {error}"
        );
    }
}

#[test]
pub(crate) fn full_config_saves_preserve_local_and_sd_sample_paths() {
    for sample_path in [
        "userdata/User Kit/custom.wav",
        "sd-card/octessera/samples/kick.wav",
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner
            .apply_config_payload(sample_path_payload(sample_path))
            .unwrap();
        let assert_saved_path = |payload: &Value| {
            assert_eq!(
                payload["runtimeConfig"]["instruments"][1]["sample"]["slots"][0]["path"].as_str(),
                Some(sample_path)
            );
        };
        assert_saved_path(&runner.config_payload());

        for effect in [
            runner.platform_effect_for_action(&PlatformAction::DefaultSave),
            runner.recovery_save_effect(),
        ] {
            let payload = match effect.unwrap().unwrap() {
                RuntimePlatformEffect::StoreSaveDefault { payload, .. }
                | RuntimePlatformEffect::StoreSaveRecovery { payload } => payload,
                effect => panic!("unexpected full-save effect {effect:?}"),
            };
            assert_saved_path(&payload);
        }

        runner.config_dirty = true;
        let backup = runner
            .messages_with_snapshot()
            .unwrap()
            .into_iter()
            .find_map(|message| match message {
                RunnerMessage::PlatformEffects { effects } => {
                    effects.into_iter().find_map(|effect| match effect {
                        RuntimePlatformEffect::StoreSaveBackup { payload } => Some(payload),
                        _ => None,
                    })
                }
                _ => None,
            })
            .expect("backup save effect");
        assert_saved_path(&backup);
    }
}
