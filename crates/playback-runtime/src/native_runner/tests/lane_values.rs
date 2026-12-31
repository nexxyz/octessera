use super::bound_behavior_actions::select_layer;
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
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
        .enabled = true;
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::Y, LaneKind::Bend)
        .enabled = true;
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
    assert_eq!(controllers(&messages, &[74, 135]), vec![(135, 74)]);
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
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::FilterResonance)
        .enabled = true;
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
    ] {
        runner.edit_menu_key(key, 1).unwrap();
    }
    assert!(runner.layers[0].link.activate.slot != 0);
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

/// Switching a Filter lane off leaves the filter to the value another layer's Filter lane plays
/// on the instrument.
#[test]
fn a_filter_lane_switched_off_leaves_the_filter_another_layers_lane_plays() {
    let mut runner = lane_runner();
    let other = &mut runner.layers[1].link;
    other.activate.slot = 0;
    other.stable.slot = 0;
    other.deactivate.slot = 0;
    other
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
        .enabled = true;
    runner.refresh_all_layer_links();
    runner.rebuild_menu();
    select_layer(&mut runner, 1);
    let press = device_input(&mut runner, json!({ "type": "grid_press", "x": 6, "y": 3 }));
    let stays = controllers(&press, &[74]);
    assert_eq!(stays.len(), 1);
    select_layer(&mut runner, 0);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
    runner.catch_up_menu();
    let key = "layers.0.link.x.filterCutoff.enabled";
    assert!(runner.menu.set_bool_value_for_key(key, false));
    runner.apply_or_schedule_menu_key(key).unwrap();
    let messages = runner.messages_without_snapshot().unwrap();
    assert_eq!(controllers(&messages, &[74, 135]), stays);
}

/// Switching a Res lane off forgets only Res on an instrument another layer's Cutoff lane plays,
/// and a MIDI Inst. there keeps its CC 74.
#[test]
fn a_res_lane_switched_off_keeps_the_cutoff_another_layers_lane_plays() {
    let mut runner = lane_runner();
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
        .enabled = false;
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::FilterResonance)
        .enabled = true;
    let other = &mut runner.layers[1].link;
    other.activate.slot = 0;
    other.stable.slot = 0;
    other.deactivate.slot = 0;
    other
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
        .enabled = true;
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
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
        .enabled = false;
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::FilterResonance)
        .enabled = true;
    let other = &mut runner.layers[1].link;
    other.activate.slot = 0;
    other.stable.slot = 0;
    other.deactivate.slot = 0;
    other
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
        .enabled = true;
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
        other.lane_mut(ModulationAxis::Y, LaneKind::Bend).enabled = true;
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
