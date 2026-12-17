use super::*;
use crate::native_menu::PlatformAction;

mod delay;
mod fx;
mod synced_rates;

#[test]
pub(crate) fn usb_sd_transfer_actions_are_confirmed_and_emit_effects() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        jack_audio_required: true,
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    assert!(runner.menu.focus_item_key("usb.sdTransferStart"));

    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let snapshot = snapshot_from(&messages);
    assert_eq!(snapshot["display"]["title"], "Confirm SD2 Transfer");
    assert!(snapshot["display"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .any(|line| line.as_str().unwrap_or_default().contains("SD2")));

    runner.display.confirm_dialog.as_mut().unwrap().cursor = 1;
    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects == &vec![RuntimePlatformEffect::UsbSdTransferStart]
    )));

    assert!(runner.menu.focus_item_key("usb.sdTransferStop"));
    assert_eq!(
        runner
            .platform_effect_for_action(&PlatformAction::UsbSdTransferStop)
            .unwrap(),
        Some(RuntimePlatformEffect::UsbSdTransferStop)
    );
}

#[test]
pub(crate) fn usb_sd_transfer_start_stops_playback_and_opens_blocking_modal() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        jack_audio_required: true,
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    assert!(runner.menu.focus_item_key("usb.sdTransferStart"));

    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let messages = confirm_current_dialog(&mut runner);

    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects == &vec![RuntimePlatformEffect::UsbSdTransferStart]
    )));
    let snapshot = snapshot_from(&messages);
    assert_eq!(snapshot["display"]["title"], "SD2 Transfer");
    assert!(snapshot["display"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .any(|line| line == "Stop Transfer"));

    let blocked_messages =
        device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    assert!(!blocked_messages.iter().any(|message| matches!(
        message,
        RunnerMessage::MusicalEvents { .. } | RunnerMessage::PlatformEffects { .. }
    )));
}

#[test]
pub(crate) fn usb_sd_transfer_modal_closes_by_back_or_main_without_resuming() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        jack_audio_required: true,
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    assert!(runner.menu.focus_item_key("usb.sdTransferStart"));

    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let _ = confirm_current_dialog(&mut runner);
    let messages = device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));

    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
    assert!(runner.display.usb_sd_transfer_modal.is_none());
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects == &vec![RuntimePlatformEffect::UsbSdTransferStop]
    )));

    runner.open_usb_sd_transfer_modal();
    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert!(runner.display.usb_sd_transfer_modal.is_none());
    assert!(messages.iter().any(|message| matches!(
        message,
        RunnerMessage::PlatformEffects { effects }
            if effects == &vec![RuntimePlatformEffect::UsbSdTransferStop]
    )));
}

#[test]
pub(crate) fn recording_max_time_edits_config_payload() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.audio_io.recording_max_minutes = 14;

    assert_eq!(
        runner.config_payload()["runtimeConfig"]["recording"]["maxMinutes"],
        14
    );
}

fn first_platform_effect(messages: &[RunnerMessage]) -> Option<RuntimePlatformEffect> {
    messages.iter().find_map(|message| match message {
        RunnerMessage::PlatformEffects { effects } => effects.first().cloned(),
        _ => None,
    })
}

#[test]
pub(crate) fn play_recording_rows_and_a_bound_aux_click_start_and_stop_a_take() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.audio_io.recording_max_minutes = 7;
    runner
        .display
        .transients
        .set_recording(true, std::time::Instant::now());
    let press = |runner: &mut NativeRunner, id: &str| {
        device_input(runner, json!({ "type": "encoder_press", "id": id }))
    };
    runner.menu.open_labels(&["Play", "Recording"]);
    for (label, effect) in [
        (
            "Rec Audio",
            RuntimePlatformEffect::RecordingStartAudio { max_minutes: 7 },
        ),
        (
            "Rec A+V",
            RuntimePlatformEffect::RecordingStartAudioOled { max_minutes: 7 },
        ),
        ("Stop", RuntimePlatformEffect::RecordingStop),
    ] {
        runner.menu.select_label(label);
        assert_eq!(
            first_platform_effect(&press(&mut runner, "main")),
            Some(effect)
        );
    }

    for (label, wire, effect) in [
        (
            "Rec Audio",
            "recording.startAudio",
            RuntimePlatformEffect::RecordingStartAudio { max_minutes: 7 },
        ),
        (
            "Stop",
            "recording.stop",
            RuntimePlatformEffect::RecordingStop,
        ),
    ] {
        runner.menu.select_label(label);
        device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
        press(&mut runner, "aux1");
        device_input(
            &mut runner,
            json!({ "type": "button_fn", "pressed": false }),
        );
        assert_eq!(
            runner.config_payload()["runtimeConfig"]["auxBindings"]["aux1"]["pressAction"]
                ["action"],
            wire
        );
        assert_eq!(
            first_platform_effect(&press(&mut runner, "aux1")),
            Some(effect)
        );
    }
}

#[test]
pub(crate) fn synth_gain_edits_into_config_payload() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .menu
        .open_labels(&["Shape", "I1: Synth direct", "Synth", "Level"]);
    runner.menu.select_label("Gain");

    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let _ = device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": -10, "id": "main" }),
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );

    assert_eq!(
        runner.config_payload()["runtimeConfig"]["instruments"][0]["synth"]["amp"]["gainPct"],
        70
    );
}

/// Fn means fine on Main as on Aux, with or without Shift; Shift never changes the step.
#[test]
fn a_main_edit_turn_is_fine_with_fn_and_shift_never_changes_the_step() {
    const KEY: &str = "instruments.0.synth.ampEnv.releaseMs";
    for (buttons, step) in [
        (&[][..], 100),
        (&["button_fn"][..], 25),
        (&["button_shift"][..], 100),
        (&["button_shift", "button_fn"][..], 25),
        (&["button_combined_modifier"][..], 25),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        runner
            .apply_config_payload(config_with(
                &runner,
                json!({ "runtimeConfig": { "instruments": [{ "synth": { "ampEnv": { "releaseMs": 1000 } } }] } }),
            ))
            .unwrap();
        assert!(runner.menu.focus_item_key(KEY));
        let _ = device_input(
            &mut runner,
            json!({ "type": "encoder_press", "id": "main" }),
        );
        for button in buttons {
            let _ = device_input(&mut runner, json!({ "type": button, "pressed": true }));
        }
        let _ = device_input(
            &mut runner,
            json!({ "type": "encoder_turn", "id": "main", "delta": 1 }),
        );
        assert_eq!(
            runner.menu.number_for_key(KEY),
            Some(1000 + step),
            "{buttons:?}"
        );
    }
}

#[test]
fn fine_time_steps_above_one_second_each_show_their_own_value() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner
        .apply_config_payload(config_with(
            &runner,
            json!({ "runtimeConfig": { "instruments": [{ "synth": { "ampEnv": { "releaseMs": 1000 } } }] } }),
        ))
        .unwrap();
    assert!(runner
        .menu
        .focus_item_key("instruments.0.synth.ampEnv.releaseMs"));
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let _ = device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let mut shown = Vec::new();
    for _ in 0..4 {
        let snapshot = runner.menu.snapshot();
        shown.push(
            snapshot.rows[snapshot.selected_row.unwrap()]
                .as_ref()
                .unwrap()
                .value
                .clone(),
        );
        let _ = device_input(
            &mut runner,
            json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
        );
    }

    assert_eq!(shown, ["1.0s", "1.03s", "1.05s", "1.08s"]);
}

#[test]
pub(crate) fn sampler_tune_edits_into_config_payload() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].name = "sampler".into();
    runner.rebuild_menu();
    runner
        .menu
        .open_labels(&["Shape", "I1: Sampler direct", "Sampler"]);
    runner.menu.select_label("Tune");

    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let _ = device_input(&mut runner, json!({ "type": "button_fn", "pressed": true }));
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 7, "id": "main" }),
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "button_fn", "pressed": false }),
    );
    let _ = device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );

    assert_eq!(
        runner.config_payload()["runtimeConfig"]["instruments"][0]["sample"]["tuneSemis"],
        7
    );
}

#[test]
pub(crate) fn sampler_extended_params_edit_into_config_payload() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].name = "sampler".into();
    runner.rebuild_menu();

    runner
        .menu
        .open_labels(&["Shape", "I1: Sampler direct", "Sampler", "Level"]);
    runner.menu.select_label("Base Vel");
    runner.menu.state.editing = true;
    runner.menu.turn(-20);
    runner.apply_current_menu_edit().unwrap();

    runner.menu.open_labels(&[
        "Shape",
        "I1: Sampler direct",
        "Sampler",
        "Level",
        "Vel Levels",
    ]);
    runner.menu.select_label("Enabled");
    runner.menu.turn(1);
    runner.apply_current_menu_edit().unwrap();

    runner.menu.open_labels(&[
        "Shape",
        "I1: Sampler direct",
        "Sampler",
        "Level",
        "Vel Levels",
    ]);
    runner.menu.select_label("High");
    runner.menu.state.editing = true;
    runner.menu.turn(-10);
    runner.apply_current_menu_edit().unwrap();

    runner
        .menu
        .open_labels(&["Shape", "I1: Sampler direct", "Sampler", "Filter"]);
    runner.menu.select_label("Type");
    runner.menu.state.editing = true;
    runner.menu.turn(1);
    runner.apply_current_menu_edit().unwrap();
    runner.menu.select_label("Cutoff");
    runner.menu.turn(-10);
    runner.apply_current_menu_edit().unwrap();

    runner
        .menu
        .open_labels(&["Shape", "I1: Sampler direct", "Sampler", "Level"]);
    runner.menu.select_label("Vel Sens");
    runner.menu.state.editing = true;
    runner.menu.turn(-25);
    runner.apply_current_menu_edit().unwrap();

    runner
        .menu
        .open_labels(&["Shape", "I1: Sampler direct", "Sampler", "Amp Env"]);
    runner.menu.select_label("Attack");
    runner.menu.state.editing = true;
    runner.menu.turn(4);
    runner.apply_current_menu_edit().unwrap();

    let sample = &runner.config_payload()["runtimeConfig"]["instruments"][0]["sample"];
    assert_eq!(sample["baseVelocity"], 76);
    assert_eq!(sample["velocityLevelsEnabled"], true);
    assert_eq!(sample["velocityLevels"]["high"], 110);
    assert_eq!(sample["filter"]["type"], "highpass");
    assert_eq!(sample["filter"]["cutoffHz"], 15254);
    assert_eq!(sample["amp"]["velocitySensitivityPct"], 75);
    assert_eq!(sample["ampEnv"]["attackMs"], 20);
}
