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
    assert_eq!(controllers(&messages, &[135]), vec![(135, 0)]);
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
