//! A tile's lane values ride with its press: whatever merges, drops or reorders the press takes
//! the filter CCs and bend right before it along.

use super::arp_fixtures::arp_key;
use super::*;
use crate::native_runner::held_keys::{KeyEvent, Sound};
use crate::native_runner::tick_keys::drop_presses;
use realtime_engine::synth::{bend_position, BEND_MSB};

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

/// Dropping a press drops the internal and MIDI lane CCs and the bend right before it; a CC that
/// is no lane value and a release stay.
#[test]
fn dropping_a_press_drops_its_tiles_lane_values_and_nothing_else() {
    let mut keys = vec![
        cutoff(10, false),
        cutoff(20, true),
        lane_bend(100),
        press(60, 100),
        cutoff(30, true),
        KeyEvent::Control {
            midi: true,
            lane: true,
            event: MusicalEvent::Cc {
                channel: 2,
                controller: 71,
                value: 40,
            },
        },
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

/// What `sound_keys` plays of two layers' presses of one key of one slot on one tick, at
/// `velocities`, the first with a cutoff of 20 and half of Bend Range 12 down, the second with 90
/// and half up: the filter, bend MSB and note-on of each sound.
fn merged(velocities: (u8, u8)) -> Vec<String> {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.instruments[0].bend_range = 12;
    let mut events = RoutedMusicalEvents {
        keys: vec![
            cutoff(20, true),
            lane_bend(4096),
            press(60, velocities.0),
            cutoff(90, true),
            lane_bend(12288),
            press(60, velocities.1),
        ],
        ..RoutedMusicalEvents::default()
    };
    runner.sound_keys(&mut events);
    events
        .audio
        .iter()
        .filter_map(|event| match *event {
            MusicalEvent::Cc {
                controller: 74,
                value,
                ..
            } => Some(format!("cc74 {value}")),
            MusicalEvent::Cc {
                controller: BEND_MSB,
                value,
                ..
            } => Some(format!("bend {value}")),
            MusicalEvent::NoteOn { velocity, .. } => Some(format!("on v{velocity}")),
            _ => None,
        })
        .collect()
}

/// The louder press wins whole in its own place, with its tile's lane values; a quieter press
/// leaves with its own, so no bend follows the surviving note-on.
#[test]
fn a_merged_press_sounds_with_the_loudest_tiles_lane_values() {
    let down = format!("bend {}", bend_position(-6.0) >> 7);
    let up = format!("bend {}", bend_position(6.0) >> 7);
    assert_eq!(merged((80, 100)), ["cc74 90", &up, "on v100"]);
    assert_eq!(merged((100, 80)), ["cc74 20", &down, "on v100"]);
}

/// A press from tile `x` at `pitch` and `velocity`, with the Filter Cutoff lane value
/// `cutoff_value` right before it, as routing and each Arp copy send it.
fn tile_press_with_cutoff(x: usize, cutoff_value: u8, pitch: u8, velocity: u8) -> Vec<KeyEvent> {
    let KeyEvent::Press(mut key) = press(pitch, velocity) else {
        unreachable!("a press");
    };
    key.lane_source = Some(crate::native_runner::modulation::tile_routing::LaneSource {
        intent: platform_core::TileTriggerIntent {
            x,
            y: 0,
            kind: platform_core::TileTriggerKind::Activate,
            degree: 0,
            intensity: platform_core::DEFAULT_TILE_INTENSITY,
        },
        finger: None,
    });
    vec![cutoff(cutoff_value, true), KeyEvent::Press(key)]
}

/// `presses` with a lane bend of `share` ahead of their lane values.
fn bent(share: u16, presses: Vec<KeyEvent>) -> Vec<KeyEvent> {
    [vec![lane_bend(share)], presses].concat()
}

fn deduped(presses: &[Vec<KeyEvent>]) -> Vec<String> {
    let mut events = RoutedMusicalEvents {
        keys: presses.concat(),
        ..RoutedMusicalEvents::default()
    };
    crate::native_runner::tick_keys::dedupe_note_ons(&mut events, &[]);
    shape(&events.keys)
}

/// Each Octaves copy carries its own tile's values, so a merge keeps the winner where it is and
/// drops the loser with its own values, whichever copy of which tile merges.
#[test]
fn a_merged_octaves_copy_leaves_with_its_own_tiles_lane_values() {
    assert_eq!(
        deduped(&[
            bent(100, tile_press_with_cutoff(0, 20, 60, 80)),
            bent(100, tile_press_with_cutoff(0, 20, 72, 80)),
            tile_press_with_cutoff(1, 30, 60, 100),
        ]),
        [
            "bend 100",
            "cc 20 lane",
            "on 72 v80",
            "cc 30 lane",
            "on 60 v100"
        ]
    );
    assert_eq!(
        deduped(&[
            tile_press_with_cutoff(0, 20, 72, 80),
            tile_press_with_cutoff(1, 30, 60, 100),
            tile_press_with_cutoff(1, 30, 72, 100),
        ]),
        ["cc 30 lane", "on 60 v100", "cc 30 lane", "on 72 v100"]
    );
}

/// A ChordStrike turn with Octaves 1 strikes both keys and their octaves in pitch order, which
/// puts a copy of another tile between a key and its own copy; each note-on still comes right
/// after its own tile's Filter Cutoff value.
#[test]
fn each_chord_strike_octaves_copy_comes_with_its_own_tiles_lane_values() {
    let mut runner = super::arp_pool::arp_keys(ArpMode::ChordStrike, "1/8");
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.layers[0].link.x.filter_cutoff.enabled = true;
    runner.layers[0].link.arp.octave_spread = 1;
    runner.rebuild_menu();
    super::arp_pool::press(&mut runner, 1);
    super::arp_pool::press(&mut runner, 3);
    let events = super::midi_note_in::audio(&internal_pulses(&mut runner, 24));
    let mut cutoffs = std::collections::BTreeMap::new();
    let mut struck = 0;
    for (index, event) in events.iter().enumerate() {
        let MusicalEvent::NoteOn { note, .. } = *event else {
            continue;
        };
        let Some(MusicalEvent::Cc {
            controller: 74,
            value,
            ..
        }) = index.checked_sub(1).map(|before| &events[before])
        else {
            panic!("note {note} has no cutoff right before it: {events:?}");
        };
        assert_eq!(
            *cutoffs.entry(note % 12).or_insert(value),
            value,
            "{events:?}"
        );
        struck += 1;
    }
    assert!(struck >= 4, "{events:?}");
    assert_eq!(cutoffs.len(), 2, "{events:?}");
    assert_ne!(cutoffs.values().next(), cutoffs.values().last());
}

/// Restamping a tile drops its press still waiting for a Delay Stamp, and its X Cutoff value
/// with it.
#[test]
fn a_restamp_dropped_delay_copy_takes_its_lane_values_along() {
    use super::sampler_tiles::{held_on, intent, route, sampler_runner};
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.x.filter_cutoff.enabled = true;
    runner.layers[0].link.stamp_every_tile("1/2", 0);
    let on = [Some(intent(1, platform_core::TileTriggerKind::Activate))];
    assert!(route(&mut runner, vec![held_on()], &on).is_empty());
    let waiting = |runner: &NativeRunner| {
        let queues = runner.delayed_link_events.iter().flatten();
        let keys = queues.flat_map(|entry| &entry.events.keys);
        shape(&keys.cloned().collect::<Vec<_>>())
    };
    assert_eq!(waiting(&runner).len(), 2, "{:?}", waiting(&runner));
    runner.handle_sample_assignment_grid_press(0, 5, 1, 0);
    assert_eq!(waiting(&runner), Vec::<String>::new());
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

/// A muted MIDI Inst. strikes nothing, so its tile's X Cutoff lane sends no CC74 either.
#[test]
fn a_muted_midi_inst_sends_no_lane_values() {
    let mut runner = super::bend_destination::midi_inst_runner();
    runner.layers[0].link.x.filter_cutoff.enabled = true;
    runner.rebuild_menu();
    let cutoffs = |runner: &mut NativeRunner| {
        let press = device_input(runner, json!({ "type": "grid_press", "x": 2, "y": 3 }));
        device_input(runner, json!({ "type": "grid_release", "x": 2, "y": 3 }));
        press
            .iter()
            .filter_map(|message| match message {
                RunnerMessage::MidiEvents { events } => Some(events),
                _ => None,
            })
            .flatten()
            .filter(|event| matches!(event, MusicalEvent::Cc { controller: 74, .. }))
            .count()
    };
    assert_eq!(cutoffs(&mut runner), 1);
    runner.toggle_instrument_mute(0);
    assert_eq!(cutoffs(&mut runner), 0);
}
