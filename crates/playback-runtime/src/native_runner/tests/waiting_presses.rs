//! Presses and releases waiting for a row's Delay or Retrig on a Sampler: each On and each Off
//! plays on its own once its Delay is up, and any Off of a key ends whatever holds it.

use super::super::held_keys::KeyEvent;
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

/// Tile A's Off waits for its Delay while tile B strikes A's key: B's press drops nothing, and
/// A's Off, once due, ends the key B struck.
#[test]
fn a_waiting_off_is_never_dropped() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.deactivate.timing.delay = link_delay("1/2");
    route(
        &mut runner,
        vec![held_on()],
        &at(1, TileTriggerKind::Activate),
    );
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
            .flat_map(|entry| &entry.events.keys)
            .filter(|event| matches!(event, KeyEvent::Release { .. }))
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
    runner.layers[0].link.deactivate.timing.delay = link_delay("7/8");
    route(
        &mut runner,
        vec![held_on()],
        &at(1, TileTriggerKind::Activate),
    );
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
    runner.layers[0].link.activate.timing.retrigger_count = 2;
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

/// A restamp of tile 1 to another pad drops every press of the old pad still waiting on that
/// slot, tile 2's too, as no release names the old pad for either any more.
#[test]
fn a_restamp_drops_every_waiting_press_of_the_old_pad() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.activate.timing.delay = link_delay("1/2");
    let old_pad = runner.tile_pads(0)[1];
    assert_eq!(
        runner.tile_pads(0)[2],
        old_pad,
        "both tiles start on one pad"
    );
    route(
        &mut runner,
        vec![held_on()],
        &at(2, TileTriggerKind::Activate),
    );
    let waits_on_old_pad = |runner: &NativeRunner| {
        runner.delayed_link_events[0]
            .iter()
            .flat_map(|entry| entry.events.presses())
            .any(|press| press.sound.pad() == old_pad)
    };
    assert!(
        waits_on_old_pad(&runner),
        "tile 2's press waits on the old pad"
    );
    runner.handle_sample_assignment_grid_press(0, 5, 1, 0);
    assert!(!waits_on_old_pad(&runner));
    assert!(land_waiting(&mut runner, 0)
        .iter()
        .all(|landed| landed.presses().count() == 0));
}

/// A One-Shot press that ignores note-offs, still waiting for its On Delay when the slot turns
/// Hold, lands as a held key; the next Off of that key, from any tile, ends it.
#[test]
fn a_waiting_press_landing_on_a_slot_gone_hold_holds_its_key_until_the_next_off() {
    let mut runner = sampler_runner("oneshot");
    runner.instruments[0].note_off_cuts = false;
    runner.layers[0].link.activate.timing.delay = link_delay("1/2");
    route(
        &mut runner,
        vec![held_on()],
        &at(1, TileTriggerKind::Activate),
    );
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.sync_engine_runtime_config();
    layer_steps(&mut runner, 2);
    assert_eq!(runner.held_keys.held_count(), 1, "it lands held");
    runner.layers[0].link.activate.timing.delay = link_delay("0");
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
