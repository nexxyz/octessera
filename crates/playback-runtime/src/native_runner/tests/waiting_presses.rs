//! Presses and releases waiting for their tile's Delay Stamp on a Sampler: each On and each Off
//! plays on its own once its Delay is up, on what its pad has by then, and any Off of a key ends
//! whatever holds it.

use super::super::link_events::LinkEvent;
use super::sampler_tiles::{held_on, intent, off, route, sampler_runner};
use super::*;
use platform_core::TileTriggerKind;

fn layer_steps(runner: &mut NativeRunner, count: usize) {
    for _ in 0..count {
        internal_pulses(runner, runner.step_pulses_for_layer(0));
    }
}

fn at(x: usize, kind: TileTriggerKind) -> [Option<platform_core::TileTriggerIntent>; 1] {
    [Some(intent(x, kind))]
}

/// Tile A, stamped after its press, lets go: its Off waits for the Delay while tile B strikes
/// A's key, B's press drops nothing, and A's Off, once due, ends the key B struck.
#[test]
fn a_waiting_off_is_never_dropped() {
    let mut runner = sampler_runner("hold");
    route(
        &mut runner,
        vec![held_on()],
        &at(1, TileTriggerKind::Activate),
    );
    runner.layers[0].link.set_stamp(1, "1/2", 0);
    runner.layers[0].link.paint_tile(1, 0, 1);
    route(
        &mut runner,
        vec![off()],
        &at(1, TileTriggerKind::Deactivate),
    );
    route(
        &mut runner,
        vec![held_on()],
        &at(2, TileTriggerKind::Activate),
    );
    let waiting = |runner: &NativeRunner| {
        runner.delayed_link_events[0]
            .iter()
            .flat_map(|entry| &entry.events)
            .filter(|event| matches!(event, LinkEvent::Release(_)))
            .count()
    };
    assert_eq!(waiting(&runner), 1, "B's press leaves A's Off waiting");
    assert_eq!(runner.held_keys.held_count(), 1);
    layer_steps(&mut runner, 1);
    assert_eq!(runner.held_keys.held_count(), 0, "A's Off ends B's key");
}

/// An Off waiting late in its step when a faster Step Rate brings the next step before it: the
/// step plays the Off instead of dropping it, so its note still ends.
#[test]
fn a_waiting_off_the_next_step_overtakes_still_plays() {
    let mut runner = sampler_runner("hold");
    runner.set_layer_step_rate_pulses(0, 12);
    runner.stand_on(0);
    route(
        &mut runner,
        vec![held_on()],
        &at(1, TileTriggerKind::Activate),
    );
    runner.layers[0].link.stamp_every_tile("7/8", 0);
    route(
        &mut runner,
        vec![off()],
        &at(1, TileTriggerKind::Deactivate),
    );
    internal_pulses(&mut runner, 6);
    assert_eq!(
        runner.held_keys.held_count(),
        1,
        "the Off waits for 10.5 pulses in"
    );
    runner.set_layer_step_rate_pulses(0, 4);
    internal_pulses(&mut runner, 2);
    assert!(runner.delayed_link_events[0].is_empty());
    assert_eq!(
        runner.held_keys.held_count(),
        0,
        "the next step plays the Off"
    );
}

/// A held press with a Retrig strikes its key again on each repeat, and one Off ends it.
#[test]
fn a_retrig_repeats_a_held_press() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.stamp_every_tile("0", 2);
    route(
        &mut runner,
        vec![held_on()],
        &at(1, TileTriggerKind::Activate),
    );
    let repeats = land_waiting(&mut runner, 0)
        .iter()
        .map(|landed| landed.presses().count())
        .collect::<Vec<_>>();
    assert_eq!(repeats, [1, 1]);
}

/// A pad that gets another sample while a press waits for its Delay plays the new sample when the
/// press lands; a pad emptied meanwhile plays nothing.
#[test]
fn a_waiting_press_plays_what_its_pad_has_when_it_lands() {
    let lands = |edit: fn(&mut NativeRunner)| {
        let mut runner = sampler_runner("hold");
        runner.layers[0].link.stamp_every_tile("1/2", 0);
        let on = at(1, TileTriggerKind::Activate);
        route(&mut runner, vec![held_on()], &on);
        edit(&mut runner);
        let mut landed = land_waiting(&mut runner, 0).remove(0);
        runner.sound_keys(&mut landed);
        let voices = landed.pad_hits().iter().map(|hit| hit.voice).collect();
        (voices, runner.held_keys.held_count())
    };
    assert_ne!(sampler_runner("hold").pad_voices(0)[1], Some(5));
    let restamp = |runner: &mut NativeRunner| {
        runner.handle_sample_assignment_grid_press(0, 5, 1, 0);
    };
    let empty = |runner: &mut NativeRunner| runner.instruments[0].sample_assignments.clear();
    assert_eq!(lands(restamp), (vec![5], 1));
    assert_eq!(lands(empty), (vec![], 0));
}

/// What a tile's X lane sets on its instrument already plays its own note: column 0 takes the Vel
/// Scale to half, so its first note plays at half its velocity, not only the next one.
#[test]
fn a_setting_a_tile_changes_plays_its_own_note() {
    let mut runner = super::substep_delay::quantized_keys();
    let key = "instruments.0.velocityScalePct";
    let scale = number_binding(key, "Vel Scale", 50, 150, 1);
    runner.layers[0].param_mods.slots_mut(ModulationAxis::X)[0] = Some(scale);
    device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 1 }));
    let velocities = super::midi_note_in::audio(&internal_pulses(&mut runner, 12))
        .into_iter()
        .filter_map(|event| match event {
            MusicalEvent::NoteOn { velocity, .. } => Some(velocity),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(velocities, [48]);
}

/// A MIDI slot muted while a press waits for its Delay plays nothing of it, and one unmuted
/// meanwhile plays it.
#[test]
fn a_waiting_press_hears_a_midi_mute_as_it_is_when_it_lands() {
    let lands = |muted: bool| {
        let mut runner = sampler_runner("hold");
        runner.test_set_midi_enabled(true);
        runner.instruments[0].kind = InstrumentType::Midi;
        runner.instruments[0].midi_enabled = true;
        runner.layers[0].link.stamp_every_tile("1/2", 0);
        if !muted {
            runner.toggle_instrument_mute(0);
        }
        let on = at(1, TileTriggerKind::Activate);
        route(&mut runner, vec![held_on()], &on);
        runner.toggle_instrument_mute(0);
        let mut landed = land_waiting(&mut runner, 0).remove(0);
        runner.sound_keys(&mut landed);
        landed.midi.len()
    };
    assert_eq!((lands(true), lands(false)), (0, 1));
}

/// A One-Shot press that ignores note-offs, still waiting for its tile's Delay when the slot
/// turns Hold, lands as a held key; the next Off of that key, from any tile, ends it.
#[test]
fn a_waiting_press_landing_on_a_slot_gone_hold_holds_its_key_until_the_next_off() {
    let mut runner = sampler_runner("oneshot");
    runner.instruments[0].note_off_cuts = false;
    runner.layers[0].link.set_stamp(1, "1/2", 0);
    runner.layers[0].link.paint_tile(1, 0, 1);
    route(
        &mut runner,
        vec![held_on()],
        &at(1, TileTriggerKind::Activate),
    );
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    layer_steps(&mut runner, 2);
    assert_eq!(runner.held_keys.held_count(), 1, "it lands held");
    route(
        &mut runner,
        vec![held_on()],
        &at(2, TileTriggerKind::Activate),
    );
    route(
        &mut runner,
        vec![off()],
        &at(2, TileTriggerKind::Deactivate),
    );
    assert_eq!(runner.held_keys.held_count(), 0, "the next Off ends it");
}
