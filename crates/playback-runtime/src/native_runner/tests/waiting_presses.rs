//! Presses and releases waiting for a row's Delay or Retrig on a Sampler: each On and each Off
//! plays on its own once its Delay is up, and any Off of a key ends whatever holds it.

use super::super::held_keys::KeyEvent;
use super::sampler_tiles::{held_on, intent, off, route, sampler_runner};
use super::*;
use platform_core::TileTriggerKind;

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

fn at(x: usize, kind: TileTriggerKind) -> [Option<platform_core::TileTriggerIntent>; 1] {
    [Some(intent(x, kind))]
}

/// Tile A's Off waits for its Delay while tile B strikes A's key: B's press drops nothing, and
/// A's Off, once due, ends the key B struck.
#[test]
fn a_waiting_off_is_never_dropped() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.deactivate_timing.delay_steps = 3;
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
    let held = (0..3)
        .map(|_| {
            layer_steps(&mut runner, 1);
            runner.held_keys.held_count()
        })
        .collect::<Vec<_>>();
    assert_eq!(held, [1, 1, 0], "held keys per step");
}

/// On a held Arp, tile A's Off waits out its Delay through tile B's new batch, which drops only
/// the Arp's pending presses, so A's Off can never play before A's own On.
#[test]
fn a_new_held_arp_batch_leaves_a_waiting_off_to_its_delay() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.source = ArpSource::Held;
    runner.layers[0].link.activate_timing.delay_steps = 1;
    runner.layers[0].link.deactivate_timing.delay_steps = 4;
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
    layer_steps(&mut runner, 1);
    assert_eq!(runner.held_keys.held_count(), 1, "A's On lands");
    let b = MusicalEvent::NoteOn {
        channel: 0,
        note: 64,
        velocity: 100,
        duration_ms: None,
    };
    route(&mut runner, vec![b], &at(2, TileTriggerKind::Activate));
    assert_eq!(
        runner.held_keys.held_count(),
        1,
        "B's batch leaves A's Off waiting"
    );
    let held = (0..4)
        .map(|_| {
            layer_steps(&mut runner, 1);
            runner.held_keys.held_count()
        })
        .collect::<Vec<_>>();
    assert_eq!(
        held,
        [2, 2, 1, 1],
        "held keys per step: A ends at its Delay"
    );
}

/// A tile let go with a long Off Delay and pressed again at once: the old Off ends the new note
/// of the same key when it lands.
#[test]
fn a_long_off_delay_ends_a_later_note_of_the_same_key() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.deactivate_timing.delay_steps = 2;
    let tile = |kind| at(1, kind);
    route(
        &mut runner,
        vec![held_on()],
        &tile(TileTriggerKind::Activate),
    );
    route(&mut runner, vec![off()], &tile(TileTriggerKind::Deactivate));
    route(
        &mut runner,
        vec![held_on()],
        &tile(TileTriggerKind::Activate),
    );
    layer_steps(&mut runner, 1);
    assert_eq!(runner.held_keys.held_count(), 1, "the new note sounds");
    layer_steps(&mut runner, 1);
    assert_eq!(runner.held_keys.held_count(), 0, "the old Off ends it");
}

/// A held press with a Retrig strikes its key again on each repeat, and one Off ends it.
#[test]
fn a_retrig_repeats_a_held_press() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.activate_timing.retrigger_count = 2;
    route(
        &mut runner,
        vec![held_on()],
        &at(1, TileTriggerKind::Activate),
    );
    let repeats = (0..3)
        .map(|_| runner.take_due_link_events(0).presses().count())
        .collect::<Vec<_>>();
    assert_eq!(repeats, [1, 1, 0]);
}

/// A restamp of tile 1 to another pad drops every press of the old pad still waiting on that
/// slot, tile 2's too, as no release names the old pad for either any more.
#[test]
fn a_restamp_drops_every_waiting_press_of_the_old_pad() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.activate_timing.delay_steps = 1;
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
    runner.handle_sample_assignment_grid_press(0, 5, 1, 0);
    assert_eq!(runner.take_due_link_events(0).presses().count(), 0);
}

/// A One-Shot press that ignores note-offs, still waiting for its On Delay when its tile lets go
/// and the slot turns Hold, lands as a held key; the next Off of that key, from any tile, ends it.
#[test]
fn a_waiting_press_landing_on_a_slot_gone_hold_holds_its_key_until_the_next_off() {
    let mut runner = sampler_runner("oneshot");
    runner.instruments[0].note_off_cuts = false;
    runner.layers[0].link.activate_timing.delay_steps = 2;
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
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.sync_engine_runtime_config();
    layer_steps(&mut runner, 2);
    assert_eq!(runner.held_keys.held_count(), 1, "it lands held");
    runner.layers[0].link.activate_timing.delay_steps = 0;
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
