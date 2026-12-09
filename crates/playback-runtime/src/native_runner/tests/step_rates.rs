use super::*;

#[test]
pub(crate) fn saved_step_rate_rehydrates_from_default_payload() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.layer_algorithm_step_pulses[runner.active_layer_index] = 6;
    let payload = runner.config_payload();
    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded.apply_config_payload(payload).unwrap();
    assert_eq!(loaded.layer_step_rate_pulses(loaded.active_layer_index), 6);
    assert_eq!(
        loaded.config_payload()["runtimeConfig"]["layers"][0]["build"]["stepRate"],
        "1/16"
    );
}

#[test]
pub(crate) fn triplet_step_rate_round_trips_from_default_payload() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.layer_algorithm_step_pulses[runner.active_layer_index] = 4;
    let payload = runner.config_payload();
    let mut loaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    loaded.apply_config_payload(payload).unwrap();

    assert_eq!(loaded.layer_step_rate_pulses(loaded.active_layer_index), 4);
    assert_eq!(
        loaded.config_payload()["runtimeConfig"]["layers"][0]["build"]["stepRate"],
        "1/16T"
    );
}

#[test]
pub(crate) fn per_layer_step_rates_round_trip_and_drive_non_scanning_layers() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.layers[1].behavior_id = "sequencer".into();
    runner.transport.layer_algorithm_step_pulses[0] = 6;
    runner.transport.layer_algorithm_step_pulses[1] = 24;
    runner.layers[0].link.scan_mode = ScanMode::None;
    runner.layers[1].link.scan_mode = ScanMode::None;
    runner.layers[0].link.stable.action = TriggerAction::NoteOn;
    runner.layers[1].link.stable.action = TriggerAction::NoteOn;
    runner.refresh_active_mapping_config();
    runner.refresh_active_interpretation_profile();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    runner.select_active_layer(1).unwrap();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    runner.select_active_layer(0).unwrap();

    let payload = runner.config_payload();
    assert_eq!(
        payload["runtimeConfig"]["layers"][0]["build"]["stepRate"],
        "1/16"
    );
    assert_eq!(
        payload["runtimeConfig"]["layers"][1]["build"]["stepRate"],
        "1/4"
    );

    let mut restored = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    restored.apply_config_payload(payload).unwrap();
    assert_eq!(restored.transport.layer_algorithm_step_pulses[0], 6);
    assert_eq!(restored.transport.layer_algorithm_step_pulses[1], 24);

    restored.transport.transport = RuntimeTransportState::Playing;
    let _first = internal_pulses(&mut restored, 6);
    assert_eq!(restored.transport.layer_pulse_accumulators[0], 0);
    assert_eq!(restored.transport.layer_pulse_accumulators[1], 6);

    let _second = internal_pulses(&mut restored, 18);
    assert_eq!(restored.transport.layer_pulse_accumulators[0], 0);
    assert_eq!(restored.transport.layer_pulse_accumulators[1], 0);
}

#[test]
pub(crate) fn link_pitch_mapping_uses_lowest_starting_highest_and_both_axis_steps() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.layers[0].link.lowest_note = 60;
    runner.layers[0].link.starting_note = 64;
    runner.layers[0].link.highest_note = 72;
    runner.layers[0].link.scale = "major_pentatonic".into();
    runner.layers[0].link.x.pitch_steps = 2;
    runner.layers[0].link.y.pitch_steps = 5;

    let mapping = runner.mapping_config_for_layer(0);
    assert_eq!(mapping.base_midi_note, 60);
    assert_eq!(mapping.starting_midi_note, 64);
    assert_eq!(mapping.max_midi_note, 72);
    assert_eq!(mapping.column_step_degrees, 2);
    assert_eq!(mapping.row_step_degrees, 5);
    let profile = runner.interpretation_profile_for_layer(0);
    assert!(matches!(
        profile.x,
        platform_core::AxisStrategy::ScaleStep { step: 2 }
    ));
    assert!(matches!(
        profile.y,
        platform_core::AxisStrategy::ScaleStep { step: 5 }
    ));
}

#[test]
pub(crate) fn layer_mapping_derives_from_stable_base_config_and_layer_slot_defaults() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.base_mapping_config.base_midi_note = 40;
    runner.base_mapping_config.starting_midi_note = 43;
    runner.base_mapping_config.max_midi_note = 88;
    runner.base_mapping_config.activate.channel = 9;
    runner.layers[1].link.x.pitch_steps = 0;
    runner.layers[1].link.y.pitch_steps = 0;

    let layer_two_mapping = runner.mapping_config_for_layer(1);

    assert_eq!(layer_two_mapping.base_midi_note, 36);
    assert_eq!(layer_two_mapping.starting_midi_note, 60);
    assert_eq!(layer_two_mapping.max_midi_note, 74);
    assert_eq!(layer_two_mapping.activate.channel, 1);
    assert_eq!(layer_two_mapping.stable.channel, 1);
}

/// A Looper, which Play primes to step on its first clock, keeps its grid from that step when its
/// Step Rate changes while an external Start waits for that clock: 1/16T at Play, 1/32 before the
/// first clock, steps on clocks 0, 3, 6 and 9, not one clock early from the second on.
#[test]
pub(crate) fn a_step_rate_set_before_an_external_starts_first_clock_keeps_its_grid() {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "looper".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.skip_startup_splash();
    runner.test_set_midi_enabled(true);
    runner.transport.sync_source = SyncSource::External;
    runner.midi.clock_in_enabled = true;
    runner.set_layer_step_rate_pulses(0, 4);
    device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    runner.set_layer_step_rate_pulses(0, 3);
    let steps = (0..12)
        .filter(|_| {
            let before = runner.transport.layer_ticks[0];
            runner
                .send(HostMessage::MidiRealtimeClock {
                    pulses: 1,
                    arrival: None,
                })
                .unwrap();
            runner.transport.layer_ticks[0] != before
        })
        .collect::<Vec<_>>();
    assert_eq!(steps, [0, 3, 6, 9]);
}

#[test]
fn a_step_rate_edit_commits_to_its_layer_when_a_layer_switch_rekeys_the_row() {
    use super::audio_restart_persistence::{enter_edit, press, turn};
    use super::bound_behavior_actions::select_layer;
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    select_layer(&mut runner, 1);
    select_behavior(&mut runner, "sequencer");
    enter_edit(&mut runner, "algorithmStep");
    select_layer(&mut runner, 0);
    assert_eq!(runner.menu.current_key(), Some("layers.1.algorithmStep"));
    let before = runner.layer_step_rate_pulses(1);
    turn(&mut runner, 1);
    press(&mut runner);
    assert_ne!(runner.layer_step_rate_pulses(1), before);
    assert!(!runner.menu.state.editing);
    assert!(runner.display.runtime_error_presentation.is_none());
}
