use super::*;
use crate::native_runner::modulation::tile_routing::{routed_tile_events, sounded_tile_events};

#[test]
pub(crate) fn play_fx_payload_sanitizes_type_target_and_params() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.apply_play_fx_payload(&serde_json::from_value(json!({
        "selected": { "fxType": "stutter", "targetKey": "bad", "stutter": { "rateHz": 99, "depthPct": -5, "ignored": 42 } },
        "assignments": [
            { "x": 1, "y": 2, "config": { "fxType": "pitch_shift", "targetKey": "instrument_8", "params": { "semitones": 99, "cents": -200, "slideInMs": 1, "slideOutMs": 4000, "mixPct": 250 } } }
        ]
    }))
    .unwrap());

    assert_eq!(runner.play_fx_selected.target_key, "master");
    assert_eq!(runner.play_fx_selected.params["rateHz"], 32);
    assert_eq!(runner.play_fx_selected.params["depthPct"], 0);
    assert!(!runner.play_fx_selected.params.contains_key("ignored"));
    assert_eq!(runner.play_fx_assignments[0].config.params["semitones"], 24);
    assert_eq!(runner.play_fx_assignments[0].config.params["cents"], -100);
    assert_eq!(runner.play_fx_assignments[0].config.params["mixPct"], 100);
    assert_eq!(runner.play_fx_assignments[0].config.params["slideInMs"], 10);
    assert_eq!(
        runner.play_fx_assignments[0].config.params["slideOutMs"],
        3000
    );
}

#[test]
pub(crate) fn sample_assign_mode_supports_shift_row_and_fn_shift_column() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].selected_sample_slot = 2;
    runner.grid_assign = Some(GridAssign::Sample { slot: 0 });

    runner.display.ui.shift_held = true;
    runner.handle_grid_assign_press(1, 3);
    assert_eq!(runner.instruments[0].sample_assignments.len(), GRID_WIDTH);
    assert!(runner.instruments[0]
        .sample_assignments
        .iter()
        .all(|assignment| assignment.pad.tile().1 == 3 && assignment.voice == 2));

    runner.instruments[0].sample_assignments.clear();
    runner.display.ui.shift_held = false;
    runner.display.ui.combined_modifier_held = true;
    runner.handle_grid_assign_press(4, 1);
    assert_eq!(runner.instruments[0].sample_assignments.len(), GRID_HEIGHT);
    assert!(runner.instruments[0]
        .sample_assignments
        .iter()
        .all(|assignment| assignment.pad.tile().0 == 4 && assignment.voice == 2));
}

#[test]
pub(crate) fn sample_assignment_stamps_tune_and_level_and_an_exact_restamp_clears() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].sample_velocity_levels_enabled = false;
    runner.instruments[0].pad_stamp = NativePadStamp {
        tune_semis: 5,
        tune_cents: -10,
        level: Some("medium".into()),
    };
    runner.instruments[0].selected_sample_slot = 2;
    runner.grid_assign = Some(GridAssign::Sample { slot: 0 });

    runner.handle_grid_assign_press(1, 3);
    let stamped = NativePadAssignment {
        pad: Pad::of_tile(1, 3),
        voice: 2,
        level: None,
        tune_semis: 5,
        tune_cents: -10,
    };
    assert_eq!(
        runner.instruments[0].sample_assignments,
        std::slice::from_ref(&stamped)
    );

    runner.instruments[0].sample_velocity_levels_enabled = true;
    runner.handle_grid_assign_press(1, 3);
    assert_eq!(
        runner.instruments[0].sample_assignments,
        [NativePadAssignment {
            level: Some("medium".into()),
            ..stamped
        }]
    );
    runner.handle_grid_assign_press(1, 3);
    assert!(runner.instruments[0].sample_assignments.is_empty());
    assert_eq!(runner.display.toast.as_ref().unwrap().message, "Cleared");
}

#[test]
pub(crate) fn sample_assignment_velocity_level_uses_configured_values() {
    let mut instrument = NativeInstrumentSlot::new(0);
    instrument.sample_velocity_levels_enabled = true;
    instrument.sample_base_velocity = 80;
    instrument.sample_velocity_high = 127;
    instrument.sample_velocity_medium = 64;
    instrument.sample_velocity_low = 32;
    let base = NativePadAssignment {
        pad: Pad::of_tile(0, 0),
        voice: 0,
        level: None,
        tune_semis: 0,
        tune_cents: 0,
    };
    let high = NativePadAssignment {
        pad: Pad::of_tile(0, 0),
        voice: 0,
        level: Some("high".into()),
        tune_semis: 0,
        tune_cents: 0,
    };
    let medium = NativePadAssignment {
        pad: Pad::of_tile(0, 0),
        voice: 0,
        level: Some("medium".into()),
        tune_semis: 0,
        tune_cents: 0,
    };
    let low = NativePadAssignment {
        pad: Pad::of_tile(0, 0),
        voice: 0,
        level: Some("low".into()),
        tune_semis: 0,
        tune_cents: 0,
    };

    assert_eq!(sampler_pad_velocity(127, &base, &instrument), 80);
    assert_eq!(sampler_pad_velocity(127, &high, &instrument), 127);
    assert_eq!(sampler_pad_velocity(127, &medium, &instrument), 64);
    assert_eq!(sampler_pad_velocity(127, &low, &instrument), 32);
    instrument.sample_velocity_levels_enabled = false;
    assert_eq!(sampler_pad_velocity(127, &high, &instrument), 80);
}

#[test]
pub(crate) fn link_velocity_and_filter_lanes_modulate_mapped_events() {
    let mut sense = NativeLinkLayer::default();
    *sense.lane_mut(ModulationAxis::X, LaneKind::Velocity) = NativeValueLane {
        enabled: true,
        from: 10,
        to: 110,
        grid_offset: 0,
        curve: LaneCurve::Linear,
    };
    *sense.lane_mut(ModulationAxis::Y, LaneKind::FilterCutoff) = NativeValueLane {
        enabled: true,
        from: 20,
        to: 120,
        grid_offset: 0,
        curve: LaneCurve::Linear,
    };
    let events = vec![MusicalEvent::NoteOn {
        channel: 2,
        note: 60,
        velocity: 100,
        duration_ms: Some(150),
    }];
    let intents = vec![TileTriggerIntent {
        x: 7,
        y: 7,
        degree: 0,
        kind: platform_core::TileTriggerKind::Activate,
        intensity: platform_core::DEFAULT_TILE_INTENSITY,
    }];

    let synths = (0..3).map(NativeInstrumentSlot::new).collect::<Vec<_>>();
    let out = sounded_tile_events(events, &intents, &synths, Some(&sense));

    assert!(matches!(
        out.as_slice(),
        [
            MusicalEvent::Cc {
                channel: 2,
                controller: 74,
                value: 120
            },
            MusicalEvent::NoteOn { velocity: 110, .. }
        ]
    ));
}

#[test]
pub(crate) fn midi_instrument_channel_remaps_note_and_cc_events() {
    let mut instrument = NativeInstrumentSlot {
        kind: InstrumentType::Midi,
        midi_channel: 10,
        ..NativeInstrumentSlot::new(0)
    };
    instrument.midi_enabled = true;
    let mut sense = NativeLinkLayer::default();
    *sense.lane_mut(ModulationAxis::Y, LaneKind::FilterCutoff) = NativeValueLane {
        enabled: true,
        from: 20,
        to: 120,
        grid_offset: 0,
        curve: LaneCurve::Linear,
    };
    let intent = TileTriggerIntent {
        x: 0,
        y: 7,
        degree: 0,
        kind: platform_core::TileTriggerKind::Activate,
        intensity: platform_core::DEFAULT_TILE_INTENSITY,
    };

    let out = sounded_tile_events(
        vec![MusicalEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 100,
            duration_ms: Some(120),
        }],
        &[intent],
        &[instrument],
        Some(&sense),
    );

    assert!(matches!(
        out.as_slice(),
        [
            MusicalEvent::Cc { channel: 9, .. },
            MusicalEvent::NoteOn { channel: 9, .. }
        ]
    ));
}

#[test]
pub(crate) fn midi_instrument_slot_two_routes_only_to_midi_channel_one() {
    let mut instruments = vec![NativeInstrumentSlot::new(0), NativeInstrumentSlot::new(1)];
    instruments.push(NativeInstrumentSlot {
        kind: InstrumentType::Midi,
        midi_enabled: true,
        midi_channel: 2,
        note_off_cuts: true,
        ..NativeInstrumentSlot::new(2)
    });
    let intent = TileTriggerIntent {
        x: 0,
        y: 0,
        degree: 0,
        kind: platform_core::TileTriggerKind::Activate,
        intensity: platform_core::DEFAULT_TILE_INTENSITY,
    };

    let mut held = crate::native_runner::held_keys::HeldKeys::default();
    let routed = routed_tile_events(
        vec![MusicalEvent::NoteOn {
            channel: 2,
            note: 64,
            velocity: 100,
            duration_ms: Some(120),
        }],
        std::slice::from_ref(&intent),
        &instruments,
        None,
        0,
    )
    .sounded_through(&mut held, &instruments);

    assert!(routed.audio.is_empty());
    assert!(matches!(
        routed.midi.as_slice(),
        [MusicalEvent::NoteOn {
            channel: 1,
            note: 64,
            ..
        }]
    ));

    instruments[2].midi_enabled = false;
    let muted = routed_tile_events(
        vec![MusicalEvent::NoteOn {
            channel: 2,
            note: 64,
            velocity: 100,
            duration_ms: Some(120),
        }],
        std::slice::from_ref(&intent),
        &instruments,
        None,
        0,
    )
    .sounded(&instruments);
    assert!(muted.audio.is_empty());
    assert!(muted.midi.is_empty());

    instruments[2].midi_enabled = true;
    let note_off = routed_tile_events(
        vec![MusicalEvent::NoteOff {
            channel: 2,
            note: 64,
        }],
        std::slice::from_ref(&intent),
        &instruments,
        None,
        0,
    )
    .sounded_through(&mut held, &instruments);
    assert!(note_off.audio.is_empty());
    assert!(matches!(
        note_off.midi.as_slice(),
        [MusicalEvent::NoteOff {
            channel: 1,
            note: 64
        }]
    ));

    instruments[2].midi_enabled = false;
    let muted_note_off = routed_tile_events(
        vec![MusicalEvent::NoteOff {
            channel: 2,
            note: 64,
        }],
        std::slice::from_ref(&intent),
        &instruments,
        None,
        0,
    )
    .sounded(&instruments);
    assert!(muted_note_off.audio.is_empty());
    assert!(muted_note_off.midi.is_empty());
}
