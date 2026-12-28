use super::*;

fn scanning_runner(scan_sections: u8, scan_unit: &str) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.layers[0].link.scan_mode = ScanMode::Scanning;
    runner.layers[0].link.scan_axis = ScanAxis::Rows;
    runner.layers[0].link.scan_unit = scan_unit.into();
    runner.layers[0].link.scan_sections = scan_sections;
    runner.layers[0].link.activate.slot = 0;
    runner.layers[0].link.stable.slot = 0;
    scan_every_lit_step(&mut runner.layers[0].link);
    runner.refresh_all_layer_links();
    runner
}

fn add_tile(runner: &mut NativeRunner, x: usize, y: usize) {
    device_input(runner, json!({ "type": "grid_press", "x": x, "y": y }));
}

fn start(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    runner.test_set_midi_enabled(true);
    runner.send(HostMessage::MidiRealtimeStart).unwrap()
}

fn replace_sequencer_layer(runner: &mut NativeRunner, layer_index: usize) {
    let saved_state = runner.serialized_state_for_layer(layer_index).unwrap();
    runner
        .replace_layer_engine_with_config(
            layer_index,
            platform_core::get_native_behavior("sequencer").unwrap(),
            Value::Null,
            Some(saved_state),
        )
        .unwrap();
}

#[test]
fn clearing_running_sequencer_preserves_section_and_fractional_phase() {
    let mut runner = scanning_runner(2, "1/16");
    start(&mut runner);
    internal_pulses(&mut runner, 56);
    assert_eq!(runner.transport.layer_clocks[0].line.ticks, 10);
    assert_eq!(runner.transport.layer_clocks[0].line.pulses, 2);

    runner.display.ui.shift_held = true;
    device_input(&mut runner, json!({ "type": "button_a", "pressed": true }));
    runner.display.ui.shift_held = false;
    assert_eq!(runner.transport.layer_clocks[0].line.ticks, 10);
    assert_eq!(runner.transport.layer_clocks[0].line.pulses, 2);

    add_tile(&mut runner, 4, 2);
    let messages = internal_pulses(&mut runner, 4);
    assert_eq!(musical_note_ons(&messages).len(), 1);
}

#[test]
fn active_and_inactive_sequencer_replacements_keep_canonical_phase() {
    let mut runner = scanning_runner(1, "1/16");
    runner.select_layer_behavior(1, "sequencer").unwrap();
    runner.select_active_layer(1).unwrap();
    runner.layers[1].link.scan_mode = ScanMode::Scanning;
    runner.layers[1].link.scan_axis = ScanAxis::Rows;
    runner.layers[1].link.scan_unit = "1/8".into();
    runner.layers[1].link.note_preview = false;
    runner.layers[1].link.activate.slot = 0;
    runner.layers[1].link.stable.slot = 0;
    scan_every_lit_step(&mut runner.layers[1].link);
    runner.refresh_all_layer_links();
    add_tile(&mut runner, 0, 7);
    runner.select_active_layer(0).unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.transport.layer_clocks[runner.active_layer_index]
        .line
        .ticks = 9;
    runner.transport.layer_clocks[0].line.ticks = 9;
    runner.transport.layer_clocks[1].line.ticks = 7;
    runner.transport.layer_clocks[0].line.pulses = 2;
    runner.transport.layer_clocks[1].line.pulses = 11;

    replace_sequencer_layer(&mut runner, 0);
    replace_sequencer_layer(&mut runner, 1);

    assert_eq!(runner.transport.layer_clocks[0].line.ticks, 9);
    assert_eq!(runner.transport.layer_clocks[1].line.ticks, 7);
    assert_eq!(runner.transport.layer_clocks[0].line.pulses, 2);
    assert_eq!(runner.transport.layer_clocks[1].line.pulses, 11);

    let messages = internal_pulses(&mut runner, 1);
    assert_eq!(musical_note_ons(&messages).len(), 1);
    assert_eq!(runner.transport.layer_clocks[1].line.ticks, 8);
    assert_eq!(runner.transport.layer_clocks[1].line.pulses, 0);
}

#[test]
fn origin_prime_uses_each_scanning_layer_rate() {
    let mut runner = scanning_runner(1, "1/16");
    runner.select_layer_behavior(1, "sequencer").unwrap();
    runner.select_active_layer(1).unwrap();
    runner.layers[1].link.scan_mode = ScanMode::Scanning;
    runner.layers[1].link.scan_axis = ScanAxis::Rows;
    runner.layers[1].link.scan_unit = "1/8".into();
    runner.refresh_all_layer_links();
    runner.select_active_layer(0).unwrap();

    start(&mut runner);
    assert_eq!(runner.transport.layer_clocks[0].line.ticks, 1);
    assert_eq!(runner.transport.layer_clocks[1].line.ticks, 1);
    assert_eq!(runner.transport.layer_clocks[0].line.pulses, 0);
    assert_eq!(runner.transport.layer_clocks[1].line.pulses, 0);
    internal_pulses(&mut runner, 5);
    assert_eq!(runner.transport.layer_clocks[0].line.ticks, 1);
    internal_pulses(&mut runner, 1);
    assert_eq!(runner.transport.layer_clocks[0].line.ticks, 2);
    assert_eq!(runner.transport.layer_clocks[1].line.ticks, 1);
    internal_pulses(&mut runner, 6);
    assert_eq!(runner.transport.layer_clocks[0].line.ticks, 3);
    assert_eq!(runner.transport.layer_clocks[1].line.ticks, 2);
}

/// The pattern sequencers scan from their pick, so like the Sequencer their first step sounds at
/// Play, together with a Sequencer on another layer.
#[test]
fn a_scanning_pattern_sequencer_plays_its_first_step_at_play() {
    for behavior in [
        "euclid",
        "polyrhythm",
        "breaks",
        "clave",
        "groove",
        "contour",
        "cadence",
    ] {
        let mut runner = scanning_runner(1, "1/16");
        runner.select_layer_behavior(1, behavior).unwrap();
        assert_eq!(runner.layers[1].link.scan_mode, ScanMode::Scanning);
        start(&mut runner);
        let played = [0, 1].map(|layer| runner.transport.layer_clocks[layer].line.ticks);
        assert_eq!(
            played,
            [1, 1],
            "{behavior} steps at Play with the Sequencer"
        );
    }
}

#[test]
fn play_steps_every_layer_and_scans_tick_zero() {
    let mut runner = scanning_runner(1, "1/16");
    runner.test_set_midi_enabled(true);
    add_tile(&mut runner, 0, 0);
    let start_messages = device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    assert_eq!(musical_note_ons(&start_messages).len(), 1);
    assert_eq!(runner.transport.layer_clocks[0].line.pulses, 0);
    assert!(musical_note_ons(&internal_pulses(&mut runner, 1)).is_empty());

    let restart = start(&mut runner);
    assert_eq!(musical_note_ons(&restart).len(), 1);
    assert_eq!(runner.transport.layer_clocks[0].line.pulses, 0);
    assert!(musical_note_ons(&internal_pulses(&mut runner, 1)).is_empty());

    runner.send(HostMessage::MidiRealtimeStop).unwrap();
    let continued = runner.send(HostMessage::MidiRealtimeContinue).unwrap();
    assert_eq!(musical_note_ons(&continued).len(), 1);
    assert_eq!(runner.transport.layer_clocks[0].line.pulses, 0);
    runner.transport.transport = RuntimeTransportState::Paused;
    runner.transport.layer_clocks[0].line.pulses = 1;
    runner.send(HostMessage::MidiRealtimeContinue).unwrap();
    assert_eq!(runner.transport.layer_clocks[0].line.pulses, 1);

    let mut immediate = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "sequencer".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    immediate.send(HostMessage::MidiRealtimeStart).unwrap();
    assert_eq!(immediate.transport.layer_clocks[0].line.pulses, 0);
}

#[test]
fn sequencer_origin_batch_partitioning_is_invariant() {
    let mut batched = scanning_runner(1, "1/16");
    let mut partitioned = scanning_runner(1, "1/16");
    for y in 0..3 {
        add_tile(&mut batched, 0, y);
        add_tile(&mut partitioned, 0, y);
    }
    start(&mut batched);
    start(&mut partitioned);

    let batched_notes = musical_note_ons(&internal_pulses(&mut batched, 13));
    let mut partitioned_notes = Vec::new();
    for pulses in [1, 5, 7] {
        partitioned_notes.extend(musical_note_ons(&internal_pulses(&mut partitioned, pulses)));
    }

    assert_eq!(batched_notes, partitioned_notes);
    assert_eq!(
        batched.transport.layer_clocks,
        partitioned.transport.layer_clocks
    );
}

#[test]
fn sparse_sectioned_scan_has_leading_rests_and_continues_across_pages() {
    let mut runner = scanning_runner(2, "1/16");
    add_tile(&mut runner, 4, 0);
    add_tile(&mut runner, 4, 1);
    start(&mut runner);

    assert!(musical_note_ons(&internal_pulses(&mut runner, 1)).is_empty());
    assert_eq!(musical_note_ons(&pulse_by_pulse(&mut runner, 48)).len(), 1);
    assert_eq!(musical_note_ons(&internal_pulses(&mut runner, 6)).len(), 1);
}

#[test]
fn pause_resume_and_combined_trigger_gate_preserve_sequencer_phase() {
    let mut runner = scanning_runner(1, "1/16");
    add_tile(&mut runner, 0, 0);
    add_tile(&mut runner, 0, 1);
    add_tile(&mut runner, 0, 2);
    add_tile(&mut runner, 0, 3);
    assert_eq!(musical_note_ons(&start(&mut runner)).len(), 1);
    assert!(musical_note_ons(&internal_pulses(&mut runner, 1)).is_empty());
    device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    assert_eq!(runner.transport.transport, RuntimeTransportState::Paused);
    device_input(&mut runner, json!({ "type": "button_s", "pressed": true }));
    assert_eq!(musical_note_ons(&internal_pulses(&mut runner, 5)).len(), 1);

    runner.display.ui.combined_modifier_held = true;
    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    assert_eq!(runner.transport.layer_clocks[0].line.pulses, 0);
    runner.display.ui.combined_modifier_held = false;
    assert!(musical_note_ons(&internal_pulses(&mut runner, 5)).is_empty());
    assert_eq!(runner.transport.layer_clocks[0].line.pulses, 5);
    assert!(musical_note_ons(&internal_pulses(&mut runner, 1)).is_empty());
    assert_eq!(runner.transport.layer_clocks[0].line.ticks, 3);
    runner.display.ui.combined_modifier_held = true;
    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
    runner.display.ui.combined_modifier_held = false;
    assert_eq!(musical_note_ons(&internal_pulses(&mut runner, 6)).len(), 1);
}

#[test]
fn external_resync_boundary_emits_origin_tick_at_zero_without_following_duplicate() {
    let mut runner = scanning_runner(1, "1/16");
    runner.test_set_midi_enabled(true);
    runner.transport.sync_source = SyncSource::External;
    add_tile(&mut runner, 0, 0);
    add_tile(&mut runner, 0, 1);
    start(&mut runner);
    let origin_notes = musical_note_ons(
        &runner
            .send(HostMessage::MidiRealtimeClock {
                pulses: 1,
                arrival: None,
            })
            .unwrap(),
    );
    assert_eq!(origin_notes.len(), 1);

    runner.transport.current_ppqn_pulse = 95;
    runner.transport.layer_clocks[0].line.pulses = 5;
    runner.transport.pending_resync = true;
    let boundary = runner
        .send(HostMessage::MidiRealtimeClock {
            pulses: 1,
            arrival: None,
        })
        .unwrap();
    assert_eq!(musical_note_ons(&boundary), origin_notes);
    assert_eq!(runner.transport.current_ppqn_pulse, 0);
    assert_eq!(runner.transport.layer_clocks[0].line.ticks, 1);
    assert_eq!(
        runner.transport.layer_clocks[runner.active_layer_index]
            .line
            .ticks,
        1
    );
    assert_eq!(runner.transport.layer_clocks[0].line.pulses, 0);
    assert!(boundary.iter().any(|message| matches!(
        message,
        RunnerMessage::RuntimeStatus { status } if status.current_ppqn_pulse == 0
    )));

    let following = runner
        .send(HostMessage::MidiRealtimeClock {
            pulses: 1,
            arrival: None,
        })
        .unwrap();
    assert!(musical_note_ons(&following).is_empty());
    assert_eq!(runner.transport.current_ppqn_pulse, 1);
    assert_eq!(runner.transport.layer_clocks[0].line.ticks, 1);
}

#[test]
fn external_start_sounds_step_zero_on_the_first_clock_and_step_one_six_clocks_later() {
    let mut runner = scanning_runner(1, "1/16");
    add_tile(&mut runner, 0, 0);
    add_tile(&mut runner, 0, 1);
    runner.transport.sync_source = SyncSource::External;
    runner.midi.respond_to_start_stop = true;
    let clock = |runner: &mut NativeRunner| {
        musical_note_ons(
            &runner
                .send(HostMessage::MidiRealtimeClock {
                    pulses: 1,
                    arrival: None,
                })
                .unwrap(),
        )
        .len()
    };

    assert_eq!(musical_note_ons(&start(&mut runner)).len(), 0);
    assert_eq!(clock(&mut runner), 1, "the first clock is the downbeat");
    for _ in 0..5 {
        assert_eq!(clock(&mut runner), 0);
    }
    assert_eq!(clock(&mut runner), 1, "step 1 lands on the seventh clock");
}

/// A layer that starts scanning as a grid sequencer while playing, by a behavior pick, scans in
/// line with a Sequencer scanning since Play.
#[test]
fn a_sequencer_scan_started_while_playing_keeps_the_line_of_one_scanning_since_play() {
    let mut runner = scanning_runner(1, "1/16");
    runner.select_layer_behavior(1, "life").unwrap();
    runner.layers[1].link.scan_unit = "1/16".into();
    runner.transport.layer_algorithm_step_pulses[1] = 6;
    start(&mut runner);
    internal_pulses(&mut runner, 6 * 5 + 2);
    let lines = |runner: &NativeRunner| {
        [0, 1].map(|layer| runner.layers[layer].engine.interpretation_tick())
    };

    runner.select_layer_behavior(1, "euclid").unwrap();
    internal_pulses(&mut runner, 6 * 3);
    assert_eq!(
        lines(&runner),
        [9, 9],
        "a pattern sequencer picked while playing"
    );
}

fn pattern_note_on_pulses(behavior: &str) -> Vec<(u32, usize)> {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "life".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    for layer in 1..runner.layers.len() {
        runner.select_layer_behavior(layer, "none").unwrap();
    }
    runner.select_layer_behavior(0, behavior).unwrap();
    runner.edit_menu_key("layers.0.link.scanMode", 0).unwrap();
    if runner.layers[0].link.scan_mode == ScanMode::Scanning {
        runner.edit_menu_key("layers.0.link.scanMode", -1).unwrap();
    }
    assert_eq!(runner.layers[0].link.scan_mode, ScanMode::None);
    runner.transport.layer_algorithm_step_pulses[0] = 6;
    let mut pulses = Vec::new();
    let at_play = musical_note_ons(&start(&mut runner)).len();
    if at_play > 0 {
        pulses.push((0, at_play));
    }
    for pulse in 1..=240 {
        let notes = musical_note_ons(&internal_pulses(&mut runner, 1)).len();
        if notes > 0 {
            pulses.push((pulse, notes));
        }
    }
    pulses
}

/// A pattern layer that does not scan lands each change on its beat: its first step, at
/// Play, shows the grid of Play, and changes come at 1/16 steps after.
#[test]
fn a_pattern_layer_that_does_not_scan_lands_its_changes_on_the_beat() {
    assert_eq!(
        pattern_note_on_pulses("chords"),
        [(48, 6), (96, 7), (144, 7), (192, 7), (240, 6)]
    );
    assert_eq!(
        pattern_note_on_pulses("weave"),
        [(48, 7), (96, 7), (144, 5), (192, 6), (240, 5)]
    );
    assert_eq!(
        pattern_note_on_pulses("phrase"),
        [(48, 2), (96, 3), (144, 4), (192, 4), (240, 1)]
    );
    assert_eq!(
        pattern_note_on_pulses("euclid"),
        [(78, 4), (156, 5), (234, 5)]
    );
}

fn scanning_life_beside_a_sequencer() -> NativeRunner {
    let mut runner = scanning_runner(1, "1/16");
    runner.select_layer_behavior(1, "life").unwrap();
    runner.edit_menu_key("layers.1.link.scanMode", 1).unwrap();
    assert_eq!(runner.layers[1].link.scan_mode, ScanMode::Scanning);
    runner.layers[1].link.scan_unit = "1/16".into();
    runner
}

fn scan_columns(runner: &NativeRunner) -> [usize; 2] {
    [0, 1].map(|layer| runner.layers[layer].engine.interpretation_tick() % GRID_WIDTH)
}

/// Launch Layer starts a layer on the bar as Play does, with its first step there, so a behavior
/// picked later scans in line, not one column ahead.
#[test]
fn a_behavior_picked_after_a_launch_scans_in_line() {
    let mut runner = scanning_life_beside_a_sequencer();
    start(&mut runner);
    internal_pulses(&mut runner, 60);
    runner.play_live.launch[1].waiting.launch = true;
    internal_pulses(&mut runner, 42);
    runner.select_layer_behavior(1, "euclid").unwrap();
    internal_pulses(&mut runner, 18);
    let [sequencer, euclid] = scan_columns(&runner);
    assert_eq!(euclid, sequencer);
}

/// A pattern picked while stopped shows the column the playhead waits on, as the Sequencer
/// beside it does, rather than one column ahead until Play.
#[test]
fn a_pattern_picked_while_stopped_waits_on_the_same_column() {
    let mut runner = scanning_life_beside_a_sequencer();
    assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
    runner.select_layer_behavior(1, "euclid").unwrap();
    assert_eq!(scan_columns(&runner), [0, 0]);
    start(&mut runner);
    internal_pulses(&mut runner, 18);
    let [sequencer, euclid] = scan_columns(&runner);
    assert_eq!(euclid, sequencer);
}

/// Scan Mode off and on between an external Start and its first clock leaves the Sequencer on
/// its origin step: the first clock still scans column 1.
#[test]
fn scan_mode_off_and_on_before_the_first_external_clock_keeps_the_origin() {
    let mut runner = scanning_runner(1, "1/16");
    add_tile(&mut runner, 0, 0);
    runner.transport.sync_source = SyncSource::External;
    runner.midi.respond_to_start_stop = true;
    start(&mut runner);
    runner.edit_menu_key("layers.0.link.scanMode", -1).unwrap();
    runner.edit_menu_key("layers.0.link.scanMode", 1).unwrap();
    assert_eq!(runner.layers[0].link.scan_mode, ScanMode::Scanning);
    let first = runner
        .send(HostMessage::MidiRealtimeClock {
            pulses: 1,
            arrival: None,
        })
        .unwrap();
    assert_eq!(musical_note_ons(&first).len(), 1, "the origin step");
    assert_eq!(runner.layers[0].engine.interpretation_tick(), 1);
}

/// A MIDI Continue from Stopped starts like Play, whatever was changed or stepped by hand before.
#[test]
fn midi_continue_from_stopped_starts_like_play() {
    for external in [false, true] {
        let view = |start: HostMessage| {
            let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
            runner.select_layer_behavior(0, "sequencer").unwrap();
            runner.midi.respond_to_start_stop = true;
            runner.test_set_midi_enabled(true);
            runner.skip_startup_splash();
            if external {
                runner.transport.sync_source = SyncSource::External;
            }
            for (key, value) in [
                ("transport.swingA", 1),
                ("transport.swingB", 7),
                ("layers.0.build.sequencer.pagesX", 3),
                ("layers.0.build.sequencer.advanceSteps", 4),
                ("layers.0.build.sequencer.pageX", 2),
            ] {
                super::tempo_modulation::set_menu_number(&mut runner, key, value);
            }
            held(&mut runner, "button_fn", |runner| {
                turn_main(runner, 1);
            });
            runner.send(start).unwrap();
            let clock = if external {
                HostMessage::MidiRealtimeClock {
                    pulses: 2,
                    arrival: None,
                }
            } else {
                HostMessage::TransportPulseStep {
                    pulses: 1,
                    source: SyncSource::Internal,
                    at_ppqn_pulse: None,
                    request_snapshot: Some(false),
                }
            };
            runner.send(clock).unwrap();
            let engine = &runner.layers[0].engine;
            (
                engine.shown_scan_line().next(),
                engine.state().pages().map(|pages| pages.playing),
                runner.transport.swung_ppqn_pulse,
            )
        };
        let continued = view(HostMessage::MidiRealtimeContinue);
        assert_eq!(continued, view(HostMessage::MidiRealtimeStart));
        assert_eq!(continued.1, Some((1, 1)));
    }
}
