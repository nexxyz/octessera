//! A tile's lane values ride with its press: whatever merges, drops or reorders the press takes
//! the filter CCs and bend right before it along.

use super::arp_fixtures::arp_key;
use super::*;
use crate::native_runner::held_keys::{KeyEvent, Sound};
use crate::native_runner::tick_keys::drop_presses;
use realtime_engine::synth::{bend_position, BEND_LSB, BEND_MSB};

fn press(pitch: u8, velocity: u8) -> KeyEvent {
    let mut key = arp_key(0, pitch);
    key.sound = Sound::Audio {
        channel: 0,
        note: pitch,
        velocity,
    };
    KeyEvent::Press(key)
}

fn cutoff(value: u8, lane: bool) -> KeyEvent {
    KeyEvent::Control {
        midi: false,
        lane,
        event: MusicalEvent::Cc {
            channel: 0,
            controller: 74,
            value,
        },
    }
}

fn lane_bend(share: u16) -> KeyEvent {
    KeyEvent::LaneBend { slot: 0, share }
}

/// What each key is, by its note, controller or bend share.
fn shape(keys: &[KeyEvent]) -> Vec<String> {
    keys.iter()
        .map(|key| match key {
            KeyEvent::Press(press) => format!("on {} v{}", press.pitch, press.sound.velocity()),
            KeyEvent::Control {
                lane,
                event: MusicalEvent::Cc { value, .. },
                ..
            } => format!("cc {value}{}", if *lane { " lane" } else { "" }),
            KeyEvent::LaneBend { share, .. } => format!("bend {share}"),
            KeyEvent::Release { pitch, .. } => format!("off {pitch}"),
            other => format!("{other:?}"),
        })
        .collect()
}

#[test]
fn dropping_a_press_drops_its_tiles_lane_values_and_nothing_else() {
    let mut keys = vec![
        cutoff(10, false),
        cutoff(20, true),
        lane_bend(100),
        press(60, 100),
        cutoff(30, true),
        lane_bend(200),
        press(62, 100),
        KeyEvent::release(0, 60, None),
    ];
    drop_presses(
        &mut keys,
        |key| matches!(key, KeyEvent::Press(press) if press.pitch == 62),
    );
    assert_eq!(
        shape(&keys),
        ["cc 10", "cc 20 lane", "bend 100", "on 60 v100", "off 60"]
    );
    drop_presses(&mut keys, |key| matches!(key, KeyEvent::Press(_)));
    assert_eq!(shape(&keys), ["cc 10", "off 60"]);
}

/// Two layers press one key of one slot on one tick with different bends: the merged press
/// takes its lane values along, so the first tile's bend (half of Bend Range 12 down) sounds
/// before the surviving, louder note-on and none follows it.
#[test]
fn a_merged_press_leaves_with_its_lane_values() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.instruments[0].bend_range = 12;
    let mut events = RoutedMusicalEvents {
        keys: vec![
            cutoff(20, true),
            lane_bend(4096),
            press(60, 80),
            cutoff(90, true),
            lane_bend(12288),
            press(60, 100),
        ],
        ..RoutedMusicalEvents::default()
    };
    runner.sound_keys(&mut events);
    let played: Vec<_> = events
        .audio
        .iter()
        .filter_map(|event| match *event {
            MusicalEvent::Cc {
                controller, value, ..
            } if [74, BEND_MSB].contains(&controller) => Some(format!("cc{controller} {value}")),
            MusicalEvent::Cc {
                controller: BEND_LSB,
                ..
            } => None,
            MusicalEvent::NoteOn { velocity, .. } => Some(format!("on v{velocity}")),
            _ => None,
        })
        .collect();
    assert_eq!(
        played,
        [
            "cc74 20".to_owned(),
            format!("cc{BEND_MSB} {}", bend_position(-6.0) >> 7),
            "on v100".to_owned()
        ]
    );
}

/// A release that moves ahead of a press of its key moves ahead of the press's lane values too.
#[test]
fn a_release_moves_ahead_of_a_press_and_its_lane_values() {
    let mut keys = vec![
        cutoff(20, true),
        lane_bend(100),
        press(60, 100),
        KeyEvent::release(0, 60, None),
    ];
    crate::native_runner::tick_keys::releases_before_presses(&mut keys);
    assert_eq!(
        shape(&keys),
        ["off 60", "cc 20 lane", "bend 100", "on 60 v100"]
    );
}
