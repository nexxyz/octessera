use super::midi_note_in::audio;
use super::*;
use realtime_engine::synth::{bend_position, BEND_LSB, BEND_MSB};

fn lane_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.instruments[0].bend_range = 12;
    runner.layers[0].link.x.filter_cutoff.enabled = true;
    runner.layers[0].link.y.bend.enabled = true;
    runner.rebuild_menu();
    runner
}

fn controllers(messages: &[RunnerMessage], wanted: &[u8]) -> Vec<(u8, u8)> {
    audio(messages)
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::Cc {
                channel: 0,
                controller,
                value,
            } if wanted.contains(&controller) => Some((controller, value)),
            _ => None,
        })
        .collect()
}

#[test]
fn lane_values_go_out_with_a_note_on_and_never_with_its_note_off() {
    let mut runner = lane_runner();
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    assert_eq!(controllers(&press, &[74]).len(), 1);
    assert_eq!(controllers(&press, &[BEND_MSB, BEND_LSB]).len(), 2);
    let release = device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    assert!(controllers(&release, &[74, BEND_MSB, BEND_LSB]).is_empty());
}

#[test]
fn switching_a_lane_off_gives_the_slot_its_neutral_value_back() {
    let mut runner = lane_runner();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    for key in [
        "layers.0.link.x.filterCutoff.enabled",
        "layers.0.link.y.bend.enabled",
    ] {
        assert!(runner.menu.set_bool_value_for_key(key, false), "{key}");
        runner.apply_or_schedule_menu_key(key).unwrap();
    }
    let messages = runner.messages_without_snapshot().unwrap();
    assert_eq!(
        controllers(&messages, &[74, 135]),
        vec![(74, 64), (135, 74)]
    );
    let bend = controllers(&messages, &[BEND_MSB, BEND_LSB]);
    let centre = bend_position(0.0);
    assert_eq!(
        bend,
        vec![
            (BEND_MSB, (centre >> 7) as u8),
            (BEND_LSB, (centre & 0x7F) as u8)
        ]
    );
}

#[test]
fn panic_and_a_patch_load_put_a_link_bend_lanes_bend_back_at_rest() {
    let centre = bend_position(0.0);
    let rest = vec![
        (BEND_MSB, (centre >> 7) as u8),
        (BEND_LSB, (centre & 0x7F) as u8),
    ];
    for load in [false, true] {
        let mut runner = lane_runner();
        let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 7 }));
        assert_ne!(
            controllers(&press, &[BEND_MSB, BEND_LSB]),
            rest,
            "the lane bends"
        );
        device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 2, "y": 7 }),
        );
        if load {
            let patch = runner.config_payload();
            runner.apply_config_payload(patch).unwrap();
        } else {
            runner
                .execute_platform_action(crate::native_menu::PlatformAction::MidiPanic)
                .unwrap();
        }
        let messages = runner.messages_without_snapshot().unwrap();
        assert_eq!(
            controllers(&messages, &[BEND_MSB, BEND_LSB]),
            rest,
            "load {load}"
        );
    }
}

/// Filter and Bend lanes whose layer moves to another instrument give the old one its own
/// cutoff, resonance and bend back, one forget message per filter CC, as switching the lanes off
/// does, instead of leaving it latched at the lanes' last values.
#[test]
fn moving_a_lane_layer_to_another_instrument_gives_the_old_one_its_filter_back() {
    let mut runner = lane_runner();
    runner.layers[0].link.x.filter_resonance.enabled = true;
    runner.instruments[1].kind = InstrumentType::Synth;
    runner.rebuild_menu();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    device_input(
        &mut runner,
        json!({ "type": "grid_release", "x": 2, "y": 3 }),
    );
    runner.messages_without_snapshot().unwrap();
    for key in [
        "layers.0.link.mapping.activate.slot",
        "layers.0.link.mapping.stable.slot",
        "layers.0.link.mapping.deactivate.slot",
        "layers.0.link.liveInst",
    ] {
        runner.edit_menu_key(key, 1).unwrap();
    }
    assert!(runner.layers[0].link.live_slot != 0);
    let messages = runner.messages_without_snapshot().unwrap();
    assert_eq!(controllers(&messages, &[135]), vec![(135, 74), (135, 71)]);
    let centre = bend_position(0.0);
    assert_eq!(
        controllers(&messages, &[BEND_MSB, BEND_LSB]),
        vec![
            (BEND_MSB, (centre >> 7) as u8),
            (BEND_LSB, (centre & 0x7F) as u8)
        ]
    );
}

/// Switching a Filter lane off leaves the filter alone on an instrument another layer's Filter
/// lane still plays.
#[test]
fn a_filter_lane_switched_off_keeps_the_filter_another_layers_lane_plays() {
    let mut runner = lane_runner();
    let other = &mut runner.layers[1].link;
    other.activate.slot = 0;
    other.stable.slot = 0;
    other.deactivate.slot = 0;
    other.live_slot = 0;
    other.x.filter_cutoff.enabled = true;
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    let key = "layers.0.link.x.filterCutoff.enabled";
    assert!(runner.menu.set_bool_value_for_key(key, false));
    runner.apply_or_schedule_menu_key(key).unwrap();
    let messages = runner.messages_without_snapshot().unwrap();
    assert!(controllers(&messages, &[135]).is_empty());
}

/// Switching a Res lane off forgets only Res on an instrument another layer's Cutoff lane plays,
/// and a MIDI Inst. there keeps its CC 74.
#[test]
fn a_res_lane_switched_off_keeps_the_cutoff_another_layers_lane_plays() {
    let mut runner = lane_runner();
    runner.layers[0].link.x.filter_cutoff.enabled = false;
    runner.layers[0].link.x.filter_resonance.enabled = true;
    let other = &mut runner.layers[1].link;
    other.activate.slot = 0;
    other.stable.slot = 0;
    other.deactivate.slot = 0;
    other.live_slot = 0;
    other.x.filter_cutoff.enabled = true;
    runner.rebuild_menu();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    let key = "layers.0.link.x.filterResonance.enabled";
    assert!(runner.menu.set_bool_value_for_key(key, false));
    runner.apply_or_schedule_menu_key(key).unwrap();
    let messages = runner.messages_without_snapshot().unwrap();
    assert_eq!(controllers(&messages, &[135]), vec![(135, 71)]);
}

/// A MIDI Inst. whose Res lane switches off gets CC 71 back at 64, the middle, as Cutoff's CC 74
/// does, and keeps CC 74 while another layer's Cutoff lane still plays it.
#[test]
fn a_res_lane_switched_off_sends_a_midi_inst_cc71_at_64() {
    let mut runner = lane_runner();
    runner.instruments[0].kind = InstrumentType::Midi;
    runner.instruments[0].midi_enabled = true;
    runner.layers[0].link.x.filter_cutoff.enabled = false;
    runner.layers[0].link.x.filter_resonance.enabled = true;
    let other = &mut runner.layers[1].link;
    other.activate.slot = 0;
    other.stable.slot = 0;
    other.deactivate.slot = 0;
    other.live_slot = 0;
    other.x.filter_cutoff.enabled = true;
    runner.rebuild_menu();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    runner.messages_without_snapshot().unwrap();
    let key = "layers.0.link.x.filterResonance.enabled";
    assert!(runner.menu.set_bool_value_for_key(key, false));
    runner.apply_or_schedule_menu_key(key).unwrap();
    let messages = runner.messages_without_snapshot().unwrap();
    let midi_filter_ccs: Vec<(u8, u8)> = messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::MidiEvents { events } => Some(events.clone()),
            _ => None,
        })
        .flatten()
        .filter_map(|event| match event {
            MusicalEvent::Cc {
                controller: controller @ (71 | 74),
                value,
                ..
            } => Some((controller, value)),
            _ => None,
        })
        .collect();
    assert_eq!(midi_filter_ccs, vec![(71, 64)]);
}

/// A Bend lane switched off, or its layer moved to another instrument, leaves the bend alone on
/// an instrument another layer's Bend lane still reaches.
#[test]
fn a_bend_lane_leaving_a_slot_keeps_the_bend_another_layers_lane_plays() {
    for move_away in [false, true] {
        let mut runner = lane_runner();
        runner.instruments[1].kind = InstrumentType::Synth;
        let other = &mut runner.layers[1].link;
        other.activate.slot = 0;
        other.stable.slot = 0;
        other.deactivate.slot = 0;
        other.live_slot = 0;
        other.y.bend.enabled = true;
        runner.rebuild_menu();
        device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 7 }));
        device_input(
            &mut runner,
            json!({ "type": "grid_release", "x": 2, "y": 7 }),
        );
        runner.messages_without_snapshot().unwrap();
        if move_away {
            for key in [
                "layers.0.link.mapping.activate.slot",
                "layers.0.link.mapping.stable.slot",
                "layers.0.link.mapping.deactivate.slot",
                "layers.0.link.liveInst",
            ] {
                runner.edit_menu_key(key, 1).unwrap();
            }
        } else {
            let key = "layers.0.link.y.bend.enabled";
            assert!(runner.menu.set_bool_value_for_key(key, false));
            runner.apply_or_schedule_menu_key(key).unwrap();
        }
        let messages = runner.messages_without_snapshot().unwrap();
        assert!(
            controllers(&messages, &[BEND_MSB, BEND_LSB]).is_empty(),
            "move away {move_away}"
        );
    }
}

/// A Filter lane switched off on a MIDI Drum gives the drum gear CC 74 back at 64 on the drum's
/// own MIDI channel, as a MIDI Inst. gets it, after the lane played it there.
#[test]
fn a_filter_lane_switched_off_sends_a_midi_drum_cc74_at_64_on_its_channel() {
    let mut runner = lane_runner();
    runner.test_set_midi_enabled(true);
    runner.instruments[0].kind = InstrumentType::MidiDrum;
    runner.instruments[0].midi_drum.settings.enabled = true;
    runner.instruments[0].midi_drum.settings.channel = 10;
    runner.instruments[0].midi_drum.assignments =
        vec![crate::native_runner::midi_drum::NativeMidiDrumTile {
            x: 2,
            y: 3,
            note: 38,
            velocity: 90,
        }];
    runner.rebuild_menu();
    runner.refresh_active_mapping_config();
    let midi_filter_ccs = |messages: &[RunnerMessage]| -> Vec<(u8, u8, u8)> {
        messages
            .iter()
            .filter_map(|message| match message {
                RunnerMessage::MidiEvents { events } => Some(events.clone()),
                _ => None,
            })
            .flatten()
            .filter_map(|event| match event {
                MusicalEvent::Cc {
                    channel,
                    controller: controller @ (71 | 74),
                    value,
                } => Some((channel, controller, value)),
                _ => None,
            })
            .collect()
    };
    let played = device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    runner.messages_without_snapshot().unwrap();
    assert!(midi_filter_ccs(&played)
        .iter()
        .any(|&(channel, controller, _)| (channel, controller) == (9, 74)));
    let key = "layers.0.link.x.filterCutoff.enabled";
    assert!(runner.menu.set_bool_value_for_key(key, false));
    runner.apply_or_schedule_menu_key(key).unwrap();
    let messages = runner.messages_without_snapshot().unwrap();
    assert_eq!(midi_filter_ccs(&messages), vec![(9, 74, 64)]);
    assert!(controllers(&messages, &[74, 135]).is_empty());
}

/// A Filter lane switched off on an Off slot sends nothing: it renders no filter and plays no
/// MIDI channel, so there is no CC 74 at 64 to send or copy to MIDI out.
#[test]
fn a_filter_lane_switched_off_on_an_off_slot_sends_nothing() {
    let mut runner = lane_runner();
    runner.instruments[0].kind = InstrumentType::None;
    runner.rebuild_menu();
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    runner.messages_without_snapshot().unwrap();
    let key = "layers.0.link.x.filterCutoff.enabled";
    assert!(runner.menu.set_bool_value_for_key(key, false));
    runner.apply_or_schedule_menu_key(key).unwrap();
    let messages = runner.messages_without_snapshot().unwrap();
    assert!(controllers(&messages, &[74, 135]).is_empty());
    assert!(!messages.iter().any(|message| matches!(
        message,
        RunnerMessage::MidiEvents { events } if events.iter().any(|event| matches!(
            event,
            MusicalEvent::Cc { controller: 71 | 74, .. }
        ))
    )));
}
