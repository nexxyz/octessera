//! An event whose intensity the layer's Offset brings to 0, on every path a tile plays by: as a
//! MIDI note-on at velocity 0 it starts no note and ends only its own tile's.

use super::intensity::{on_at, ons_at, velocities};
use super::key_model::keys_layers;
use super::scan_events::{scan_runner, set_actions};
use super::*;
use platform_core::MusicalEvent;

fn silence(runner: &mut NativeRunner) {
    runner.layers[0].link.intensity.offset = -127;
    runner.refresh_active_mapping_config();
}

#[test]
fn an_event_at_intensity_0_starts_no_note_and_ends_its_tiles_note() {
    let mut runner = keys_layers(true);
    let on = on_at(&mut runner, (2, 3), 96);
    let Some(&MusicalEvent::NoteOn { note, .. }) = on.last() else {
        panic!("no note-on in {on:?}");
    };
    silence(&mut runner);
    let silenced = on_at(&mut runner, (2, 3), 96);
    assert!(velocities(&silenced).is_empty(), "{silenced:?}");
    assert!(
        silenced
            .iter()
            .any(|event| matches!(event, MusicalEvent::NoteOff { note: off, .. } if *off == note)),
        "{silenced:?}"
    );
    assert!(velocities(&on_at(&mut runner, (2, 3), 96)).is_empty());
}

/// Two tiles on one pitch in one step: the silent one's release goes before the other's press,
/// so the pitch still sounds.
#[test]
fn a_silent_tiles_release_lets_another_tiles_press_of_its_pitch_sound() {
    let mut runner = keys_layers(true);
    runner.layers[0].link.x.pitch_steps = 0;
    runner.layers[0].link.intensity.offset = -40;
    runner.refresh_active_mapping_config();
    let played = ons_at(&mut runner, &[((2, 3), 96), ((5, 3), 30)]);
    let on = played
        .iter()
        .rposition(|event| matches!(event, MusicalEvent::NoteOn { .. }))
        .unwrap_or_else(|| panic!("no note-on in {played:?}"));
    assert!(
        !played[on..]
            .iter()
            .any(|event| matches!(event, MusicalEvent::NoteOff { .. })),
        "{played:?}"
    );
    assert_eq!(velocities(&played), [56]);
}

#[test]
fn a_silent_tile_never_joins_the_arp() {
    let mut runner = keys_layers(false);
    runner.layers[0].link.arp.mode = ArpMode::Up;
    silence(&mut runner);
    assert!(velocities(&ons_at(&mut runner, &[((2, 3), 96)])).is_empty());
    assert!(runner.link_arp.pools[0]
        .iter()
        .all(|pool| pool.keys.is_empty()));
}

/// The note-ons and note-offs a Retrig-stamped scan of one lit column plays over two laps.
fn retrig_scan(offset: Option<i32>) -> Vec<MusicalEvent> {
    let mut runner = scan_runner("hold", &[1]);
    set_actions(
        &mut runner,
        0,
        [
            TriggerAction::NoteOn,
            TriggerAction::None,
            TriggerAction::NoteOff,
        ],
    );
    runner.layers[0].link.stamp_every_tile("0", 2);
    runner.refresh_active_interpretation_profile();
    if let Some(offset) = offset {
        assert!(runner.apply_param_binding_value(
            "layers.0.link.intensity.offset",
            json!(offset),
            &mut Default::default(),
        ));
        runner.refresh_active_mapping_config();
    }
    let pulses = 2 * GRID_WIDTH as u32 * runner.step_pulses_for_layer(0);
    (0..pulses)
        .flat_map(|_| internal_pulses(&mut runner, 1))
        .filter_map(|message| match message {
            RunnerMessage::MusicalEvents { events } => Some(events),
            _ => None,
        })
        .flatten()
        .filter(|event| !matches!(event, MusicalEvent::Cc { .. }))
        .collect()
}

#[test]
fn a_scan_and_its_retrig_copies_play_the_default_intensity_as_before_and_nothing_at_0() {
    let plain = retrig_scan(None);
    assert!(velocities(&plain).len() >= 6, "{plain:?}");
    assert!(velocities(&plain).iter().all(|velocity| *velocity == 96));
    let silent = retrig_scan(Some(-127));
    assert!(silent.is_empty(), "{silent:?}");
}
