//! A tile's lane values ride with its press: whatever merges, drops or reorders the press takes
//! the filter CCs and bend right before it along.

use super::arp_fixtures::{note_pad, synth_key};
use super::*;
use crate::native_runner::held_keys::{KeyEvent, KeyRelease, Sound};
use crate::native_runner::slot_control::{ControlValue, SlotControl};
use crate::native_runner::tick_keys::drop_presses;
use realtime_engine::synth::{bend_position, BEND_MSB};

fn press(note: u8, velocity: u8) -> KeyEvent {
    let sound = Sound::Audio {
        channel: 0,
        note,
        velocity,
    };
    KeyEvent::Press(synth_key(0, note).0, Some(sound))
}

fn release(note: u8) -> KeyEvent {
    let release = KeyRelease {
        slot: 0,
        note,
        pad: note_pad(note),
        live: false,
    };
    KeyEvent::Release(release, None)
}

fn lane_value(value: ControlValue) -> KeyEvent {
    KeyEvent::Control(SlotControl { slot: 0, value })
}

fn cutoff(value: u8) -> KeyEvent {
    lane_value(ControlValue::Cutoff(value))
}

fn lane_bend(share: u16) -> KeyEvent {
    lane_value(ControlValue::Bend(share))
}

/// What each key is, by its note, filter value or bend share.
fn shape(keys: &[KeyEvent]) -> Vec<String> {
    keys.iter()
        .map(|key| match key {
            KeyEvent::Press(press, Some(sound)) => {
                format!("on {} v{}", press.note, sound.velocity())
            }
            KeyEvent::Control(control) => match control.value {
                ControlValue::Cutoff(value) => format!("cutoff {value}"),
                ControlValue::Resonance(value) => format!("res {value}"),
                ControlValue::Bend(share) => format!("bend {share}"),
            },
            KeyEvent::Release(release, _) => format!("off {}", release.note),
            other => format!("{other:?}"),
        })
        .collect()
}

/// Dropping a press drops the filter values and the bend right before it; another
/// press's and a release stay.
#[test]
fn dropping_a_press_drops_its_tiles_lane_values_and_nothing_else() {
    let mut keys = vec![
        cutoff(20),
        lane_bend(100),
        press(60, 100),
        cutoff(30),
        lane_value(ControlValue::Resonance(40)),
        lane_bend(200),
        press(62, 100),
        release(60),
    ];
    drop_presses(
        &mut keys,
        KeyEvent::is_control,
        |key| matches!(key, KeyEvent::Press(press, _) if press.note == 62),
    );
    assert_eq!(
        shape(&keys),
        ["cutoff 20", "bend 100", "on 60 v100", "off 60"]
    );
    drop_presses(&mut keys, KeyEvent::is_control, |key| {
        matches!(key, KeyEvent::Press(..))
    });
    assert_eq!(shape(&keys), ["off 60"]);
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
            cutoff(20),
            lane_bend(4096),
            press(60, velocities.0),
            cutoff(90),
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

/// A press at `note` and `velocity`, with the Filter Cutoff lane value `cutoff_value` right before
/// it, as routing and each Arp copy send it.
fn press_with_cutoff(cutoff_value: u8, note: u8, velocity: u8) -> Vec<KeyEvent> {
    vec![cutoff(cutoff_value), press(note, velocity)]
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
            bent(100, press_with_cutoff(20, 60, 80)),
            bent(100, press_with_cutoff(20, 72, 80)),
            press_with_cutoff(30, 60, 100),
        ]),
        [
            "bend 100",
            "cutoff 20",
            "on 72 v80",
            "cutoff 30",
            "on 60 v100"
        ]
    );
    assert_eq!(
        deduped(&[
            press_with_cutoff(20, 72, 80),
            press_with_cutoff(30, 60, 100),
            press_with_cutoff(30, 72, 100),
        ]),
        ["cutoff 30", "on 60 v100", "cutoff 30", "on 72 v100"]
    );
}

/// A ChordStrike turn with Octaves 1 strikes both keys and their octaves in pitch order, which
/// puts a copy of another tile between a key and its own copy; each note-on still comes right
/// after its own tile's Filter Cutoff value.
#[test]
fn each_chord_strike_octaves_copy_comes_with_its_own_tiles_lane_values() {
    let mut runner = super::arp_pool::arp_keys(ArpMode::ChordStrike, "1/8");
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
        .enabled = true;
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

/// A press waiting for its Delay Stamp on a pad emptied meanwhile lands on nothing, and its X
/// Cutoff value with it.
#[test]
fn a_press_landing_on_an_emptied_pad_sends_no_lane_values() {
    use super::sampler_tiles::{held_on, intent, route, sampler_runner};
    let mut runner = sampler_runner("hold");
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
        .enabled = true;
    runner.layers[0].link.stamp_every_tile("1/2", 0);
    let on = [Some(intent(1, platform_core::TileTriggerKind::Activate))];
    assert!(route(&mut runner, vec![held_on()], &on).is_empty());
    let waiting = |runner: &NativeRunner| {
        let queues = runner.delayed_link_events.iter().flatten();
        let events = queues.flat_map(|entry| entry.events.iter().cloned());
        shape(&events.map(KeyEvent::from).collect::<Vec<_>>())
    };
    assert_eq!(waiting(&runner).len(), 2, "{:?}", waiting(&runner));
    runner.instruments[0].sample_assignments.clear();
    let mut landed = land_waiting(&mut runner, 0).remove(0);
    runner.sound_keys(&mut landed);
    assert_eq!(landed, RoutedMusicalEvents::default());
}

/// A release that moves ahead of a press of its key moves ahead of the press's lane values too.
#[test]
fn a_release_moves_ahead_of_a_press_and_its_lane_values() {
    let mut keys = vec![cutoff(20), lane_bend(100), press(60, 100), release(60)];
    crate::native_runner::tick_keys::releases_before_presses(&mut keys);
    assert_eq!(
        shape(&keys),
        ["off 60", "cutoff 20", "bend 100", "on 60 v100"]
    );
}

/// A muted MIDI Inst. strikes nothing, so its tile's X Cutoff lane sends no CC74 either.
#[test]
fn a_muted_midi_inst_sends_no_lane_values() {
    let mut runner = super::bend_destination::midi_inst_runner();
    runner.layers[0]
        .link
        .lane_mut(ModulationAxis::X, LaneKind::FilterCutoff)
        .enabled = true;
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
