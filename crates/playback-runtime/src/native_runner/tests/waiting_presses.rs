//! Presses and releases waiting for a row's Delay or Retrig on a Sampler: which presses land,
//! which waiting Offs a landing press drops, and that every note still ends.

use super::super::algorithm::LinkRoutingInput;
use super::sampler_tiles::{held_on, intent, off, route, sampler_runner};
use super::*;
use platform_core::TileTriggerKind;

/// A One-Shot press that ignores note-offs, still waiting for its On Delay when the slot turns
/// Hold, would land as a held key; its tile let go before it lands drops it, as it drops any held
/// press, or the key would start after its only release.
#[test]
fn a_release_drops_a_waiting_one_shot_press_that_would_land_on_a_hold_slot() {
    let mut runner = sampler_runner("oneshot");
    runner.instruments[0].note_off_cuts = false;
    runner.layers[0].link.activate_timing.delay_steps = 2;
    let on = [Some(intent(1, TileTriggerKind::Activate))];
    assert!(route(&mut runner, vec![held_on()], &on).is_empty());
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.sync_engine_runtime_config();

    let off_intent = [Some(intent(1, TileTriggerKind::Deactivate))];
    route(&mut runner, vec![off()], &off_intent);
    layer_steps(&mut runner, 2);
    assert_eq!(runner.held_keys.held_count(), 0);
}

/// Two tiles on one key, each tapped while its On waits a step: the second tile's press never
/// lands, as its own Off drops it, so it drops nothing, and the first tile's Off, waiting
/// longer, still ends the first tile's note once that lands.
#[test]
fn a_press_that_never_lands_leaves_the_old_tiles_waiting_off() {
    let mut runner = sampler_runner("hold");
    let link = &mut runner.layers[0].link;
    link.activate_timing.delay_steps = 1;
    link.deactivate_timing.delay_steps = 3;
    let at = |x, kind| [Some(intent(x, kind))];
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
    runner.layers[0].link.deactivate_timing.delay_steps = 0;
    route(
        &mut runner,
        vec![off()],
        &at(2, TileTriggerKind::Deactivate),
    );
    layer_steps(&mut runner, 4);
    assert_eq!(runner.held_keys.held_count(), 0);
}

/// One-Shot presses still waiting for their Delay or Retrig when the slot turns Hold, their tile
/// already let go, never start: they would land as held keys after the only release their tile
/// sends.
#[test]
fn a_turn_to_hold_drops_one_shot_presses_whose_tile_already_let_go() {
    let mut runner = sampler_runner("oneshot");
    runner.instruments[0].note_off_cuts = false;
    runner.layers[0].link.activate_timing.delay_steps = 1;
    runner.layers[0].link.activate_timing.retrigger_count = 2;
    let at = |kind| [Some(intent(1, kind))];
    route(&mut runner, vec![held_on()], &at(TileTriggerKind::Activate));
    route(&mut runner, vec![off()], &at(TileTriggerKind::Deactivate));
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.sync_engine_runtime_config();
    layer_steps(&mut runner, 4);
    assert_eq!(runner.held_keys.held_count(), 0);
}

/// A One-Shot press whose tile lets go on the very step it falls due, on a slot that turned Hold
/// while it waited, never starts: the step's release is the only one its tile sends.
#[test]
fn a_release_on_the_step_a_one_shot_press_lands_on_a_slot_gone_hold_drops_it() {
    let mut runner = sampler_runner("oneshot");
    runner.instruments[0].note_off_cuts = false;
    runner.layers[0].link.activate_timing.delay_steps = 1;
    let on = [Some(intent(1, TileTriggerKind::Activate))];
    assert!(route(&mut runner, vec![held_on()], &on).is_empty());
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.sync_engine_runtime_config();

    let due = runner.take_due_link_entries(0);
    let off_intent = [Some(intent(1, TileTriggerKind::Deactivate))];
    let step = runner
        .route_events_with_link_timing(
            0,
            LinkRoutingInput {
                events: vec![off()],
                event_intents: &off_intent,
                transpose_offset: 0,
            },
        )
        .unwrap();
    let mut due = runner.land_due_link_entries(0, due, Some(&step));
    due.extend(step);
    runner.sound_keys(&mut due);
    assert_eq!(runner.held_keys.held_count(), 0);
}

fn layer_steps(runner: &mut NativeRunner, count: usize) {
    for _ in 0..count {
        runner
            .send(HostMessage::TransportPulseStep {
                pulses: runner.step_pulses_for_layer(0),
                source: SyncSource::Internal,
                at_ppqn_pulse: None,
                request_snapshot: Some(false),
            })
            .unwrap();
    }
}

/// Tile B's press of A's key lands while B is held: it drops A's waiting Off, which would
/// otherwise cut B's note.
#[test]
fn a_press_that_lands_drops_the_old_tiles_waiting_off() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.deactivate_timing.delay_steps = 3;
    let at = |x, kind| [Some(intent(x, kind))];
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
    runner.layers[0].link.activate_timing.delay_steps = 1;
    route(
        &mut runner,
        vec![held_on()],
        &at(2, TileTriggerKind::Activate),
    );
    layer_steps(&mut runner, 4);
    assert_eq!(runner.held_keys.held_count(), 1, "B still sounds");
}

/// With fixed Delays, tile A's Off waits while tile B strikes A's key and A is pressed again: B's
/// landing press drops A's older Off, since A's waiting press came after that Off and is not the
/// note it ends, so B's note sounds on while B is lit.
#[test]
fn a_tiles_later_press_does_not_keep_its_older_off_from_a_landing_press() {
    let mut runner = sampler_runner("hold");
    let link = &mut runner.layers[0].link;
    link.activate_timing.delay_steps = 3;
    link.deactivate_timing.delay_steps = 4;
    let at = |x, kind| [Some(intent(x, kind))];
    route(
        &mut runner,
        vec![held_on()],
        &at(1, TileTriggerKind::Activate),
    );
    layer_steps(&mut runner, 3);
    assert_eq!(runner.held_keys.held_count(), 1, "A sounds");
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
    layer_steps(&mut runner, 2);
    route(
        &mut runner,
        vec![held_on()],
        &at(1, TileTriggerKind::Activate),
    );
    let held = (0..3)
        .map(|_| {
            layer_steps(&mut runner, 1);
            runner.held_keys.held_count()
        })
        .collect::<Vec<_>>();
    assert_eq!(held, [1, 1, 1], "held keys per step after A's second press");
}

/// A tile let go with an Off Delay and pressed again at once: the new note is not cut by the
/// old Off.
#[test]
fn an_off_delay_never_cuts_the_tiles_next_note() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.deactivate_timing.delay_steps = 2;
    let at = |kind| [Some(intent(1, kind))];
    route(&mut runner, vec![held_on()], &at(TileTriggerKind::Activate));
    route(&mut runner, vec![off()], &at(TileTriggerKind::Deactivate));
    route(&mut runner, vec![held_on()], &at(TileTriggerKind::Activate));
    layer_steps(&mut runner, 3);
    assert_eq!(runner.held_keys.held_count(), 1);
}

/// Tile A is tapped with its On and Off both waiting, the Delays go to 0, and tile B strikes and
/// lets go of the same key at once: B's landing press must not drop A's waiting Off, whose own
/// press has not landed yet, or A's note lands later with nothing left to end it.
#[test]
fn a_landing_press_keeps_a_waiting_off_whose_own_press_still_waits() {
    let mut runner = sampler_runner("hold");
    let link = &mut runner.layers[0].link;
    link.activate_timing.delay_steps = 2;
    link.deactivate_timing.delay_steps = 3;
    let at = |x, kind| [Some(intent(x, kind))];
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
    let link = &mut runner.layers[0].link;
    link.activate_timing.delay_steps = 0;
    link.deactivate_timing.delay_steps = 0;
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
    let held = (0..6)
        .map(|_| {
            layer_steps(&mut runner, 1);
            runner.held_keys.held_count()
        })
        .collect::<Vec<_>>();
    assert_eq!(held.last(), Some(&0), "held keys per step: {held:?}");
}
