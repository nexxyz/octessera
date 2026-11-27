use super::super::algorithm::LinkRoutingInput;
use super::*;
use platform_core::TileTriggerKind;

fn intent(x: usize, kind: TileTriggerKind) -> platform_core::TileTriggerIntent {
    platform_core::TileTriggerIntent {
        x,
        y: 0,
        degree: 0,
        kind,
    }
}

fn held_on() -> MusicalEvent {
    MusicalEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
        duration_ms: None,
    }
}

fn off() -> MusicalEvent {
    MusicalEvent::NoteOff {
        channel: 0,
        note: 60,
    }
}

fn sampler_runner(note_behavior: &str) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].note_behavior = NoteBehavior::from_wire_name(note_behavior).unwrap();
    runner.instruments[0].sample_assignments = [(1, 2), (2, 2), (3, 2)]
        .into_iter()
        .map(|(x, sample_slot)| NativeSampleAssignment {
            x,
            y: 0,
            sample_slot,
            level: None,
            tune_semis: x as i8,
            tune_cents: 0,
        })
        .collect();
    runner.sync_engine_runtime_config();
    runner
}

fn route(
    runner: &mut NativeRunner,
    events: Vec<MusicalEvent>,
    intents: &[Option<platform_core::TileTriggerIntent>],
) -> Vec<crate::protocol::TileHit> {
    let mut routed = runner
        .route_events_with_link_timing(
            0,
            LinkRoutingInput {
                events,
                event_intents: intents,
                transpose_offset: 0,
            },
        )
        .unwrap();
    runner.sound_keys(&mut routed);
    routed.tiles
}

/// A note-off ends its pitch's sample, whatever tile picked the sample.
#[test]
fn a_tile_note_off_ends_the_sample_another_tile_on_its_pitch_picked() {
    let mut runner = sampler_runner("hold");
    let started = route(
        &mut runner,
        vec![held_on()],
        &[Some(intent(1, TileTriggerKind::Activate))],
    );
    assert_eq!(started.iter().map(|hit| hit.tile).collect::<Vec<_>>(), [1]);
    let released = route(
        &mut runner,
        vec![off()],
        &[Some(intent(2, TileTriggerKind::Deactivate))],
    );
    assert_eq!(
        released
            .iter()
            .map(|hit| (hit.tile, hit.velocity))
            .collect::<Vec<_>>(),
        [(1, 0)]
    );
}

/// Two tiles on one pitch press one key: the second strikes it again with its own sample, and
/// the first note-off ends that sample.
#[test]
fn a_second_tile_on_a_held_pitch_strikes_the_key_again_with_its_own_sample() {
    let mut runner = sampler_runner("hold");
    route(
        &mut runner,
        vec![held_on(), held_on()],
        &[
            Some(intent(1, TileTriggerKind::Activate)),
            Some(intent(2, TileTriggerKind::Activate)),
        ],
    );
    let released = route(
        &mut runner,
        vec![off()],
        &[Some(intent(1, TileTriggerKind::Deactivate))],
    );
    assert_eq!(
        released
            .iter()
            .map(|hit| (hit.tile, hit.velocity))
            .collect::<Vec<_>>(),
        [(2, 0)]
    );
    assert!(route(&mut runner, vec![off()], &[None]).is_empty());
}

#[test]
fn an_earlier_tile_release_cancels_its_delayed_held_tile_on() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.activate_timing.delay_steps = 2;
    assert!(route(
        &mut runner,
        vec![held_on()],
        &[Some(intent(1, TileTriggerKind::Activate))]
    )
    .is_empty());
    route(
        &mut runner,
        vec![off()],
        &[Some(intent(1, TileTriggerKind::Deactivate))],
    );
    for _ in 0..3 {
        assert_eq!(runner.take_due_link_events(0).presses().count(), 0);
    }
}

#[test]
fn held_tiles_do_not_retrigger_and_an_arp_passes_tile_releases_on() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.activate_timing.retrigger_count = 2;
    route(
        &mut runner,
        vec![held_on()],
        &[Some(intent(1, TileTriggerKind::Activate))],
    );
    assert!(runner.take_due_link_events(0).is_empty());

    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.source = ArpSource::Simultaneous;
    let released = route(
        &mut runner,
        vec![off()],
        &[Some(intent(1, TileTriggerKind::Deactivate))],
    );
    assert_eq!(
        released.iter().map(|hit| hit.velocity).collect::<Vec<_>>(),
        [0],
        "the looping sample ends with its tile"
    );
}

#[test]
fn layer_drain_releases_held_and_still_sounding_one_shot_tiles() {
    for (behavior, expected_releases) in [("oneshot", 1), ("hold", 1)] {
        let mut runner = sampler_runner(behavior);
        runner
            .send(HostMessage::DeviceInput {
                input: json!({ "type": "grid_press", "x": 1, "y": 0 }),
                request_snapshot: None,
            })
            .unwrap();
        runner.display.ui.combined_modifier_held = true;
        let drained = runner
            .send(HostMessage::DeviceInput {
                input: json!({ "type": "grid_press", "x": 0, "y": 0 }),
                request_snapshot: None,
            })
            .unwrap();
        let releases = drained
            .iter()
            .flat_map(|message| match message {
                RunnerMessage::TileHits { hits } => hits.clone(),
                _ => Vec::new(),
            })
            .filter(|hit| hit.velocity == 0)
            .count();
        assert_eq!(releases, expected_releases, "{behavior}");
    }
}

/// On a Sampler a key is its pitch on one sample pad: tile 3's Off, on another sample, spares the
/// One-Shot sample tile 1 still plays on that pitch.
#[test]
fn a_one_shot_sampler_tiles_off_spares_another_lit_tile_on_its_pitch() {
    let mut runner = sampler_runner("oneshot");
    runner.instruments[0].sample_assignments[2].sample_slot = 5;
    route(
        &mut runner,
        vec![held_on()],
        &[Some(intent(1, TileTriggerKind::Activate))],
    );
    let released = route(
        &mut runner,
        vec![off()],
        &[Some(intent(3, TileTriggerKind::Deactivate))],
    );
    assert!(released.is_empty(), "tile 1 keeps sounding: {released:?}");
}

/// Tiles in a row on one pitch with their own samples are different keys, so on a Hold Sampler
/// they all sound together.
#[test]
fn hold_sampler_tiles_with_their_own_samples_all_sound_on_one_step() {
    let mut runner = sampler_runner("hold");
    for (index, assignment) in runner.instruments[0]
        .sample_assignments
        .iter_mut()
        .enumerate()
    {
        assignment.sample_slot = index;
    }
    let started = route(
        &mut runner,
        vec![held_on(), held_on(), held_on()],
        &[
            Some(intent(1, TileTriggerKind::Activate)),
            Some(intent(2, TileTriggerKind::Activate)),
            Some(intent(3, TileTriggerKind::Activate)),
        ],
    );
    assert_eq!(
        started
            .iter()
            .map(|hit| (hit.tile, hit.velocity > 0))
            .collect::<Vec<_>>(),
        [(1, true), (2, true), (3, true)]
    );
    assert_eq!(runner.held_keys.held_count(), 3);
}

/// Restamping a held tile to another sample ends the key it holds on its old pad at once; the
/// tile's later Off then acts on the new pad.
#[test]
fn restamping_a_held_tile_ends_its_old_pad_and_its_off_acts_on_the_new_one() {
    let mut runner = sampler_runner("hold");
    let started = route(
        &mut runner,
        vec![held_on()],
        &[Some(intent(1, TileTriggerKind::Activate))],
    );
    assert_eq!(started.len(), 1);
    let old_pad = started[0].voice;

    runner.handle_sample_assignment_grid_press(0, 5, 1, 0);
    let restamped = runner.messages_without_snapshot().unwrap();
    let ended = restamped
        .iter()
        .flat_map(|message| match message {
            RunnerMessage::TileHits { hits } => hits.clone(),
            _ => Vec::new(),
        })
        .map(|hit| (hit.tile, hit.voice, hit.velocity))
        .collect::<Vec<_>>();
    assert_eq!(ended, [(1, old_pad, 0)]);
    assert_eq!(runner.held_keys.held_count(), 0);

    let again = route(
        &mut runner,
        vec![held_on()],
        &[Some(intent(1, TileTriggerKind::Activate))],
    );
    assert_eq!(again[0].voice, 5);
    let released = route(
        &mut runner,
        vec![off()],
        &[Some(intent(1, TileTriggerKind::Deactivate))],
    );
    assert_eq!(
        released
            .iter()
            .map(|hit| (hit.voice, hit.velocity))
            .collect::<Vec<_>>(),
        [(5, 0)]
    );
}

/// Restamping a tile whose held press still waits for its On Delay drops that press: it would
/// start the old pad after the restamp, where the tile's Off, now on the new pad, cannot end it.
#[test]
fn restamping_a_tile_drops_its_held_press_waiting_for_its_delay() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.activate_timing.delay_steps = 1;
    let on = [Some(intent(1, TileTriggerKind::Activate))];
    assert!(route(&mut runner, vec![held_on()], &on).is_empty());

    runner.handle_sample_assignment_grid_press(0, 5, 1, 0);
    let mut due = runner.take_due_link_events(0);
    runner.sound_keys(&mut due);
    let off_intent = [Some(intent(1, TileTriggerKind::Deactivate))];
    route(&mut runner, vec![off()], &off_intent);
    assert_eq!(runner.held_keys.held_count(), 0, "{:?}", due.tiles);
}

/// A One-Shot press that ignores note-offs, still waiting for its On Delay when the slot turns
/// Hold, lands as a held key; restamping its tile meanwhile drops it all the same, or it would
/// start the old pad where the tile's Off, on the new pad, cannot end it.
#[test]
fn restamping_drops_a_waiting_one_shot_press_that_would_land_on_a_hold_slot() {
    let mut runner = sampler_runner("oneshot");
    runner.instruments[0].note_off_cuts = false;
    runner.layers[0].link.activate_timing.delay_steps = 1;
    let on = [Some(intent(1, TileTriggerKind::Activate))];
    assert!(route(&mut runner, vec![held_on()], &on).is_empty());
    runner.instruments[0].note_behavior = NoteBehavior::Hold;
    runner.sync_engine_runtime_config();

    runner.handle_sample_assignment_grid_press(0, 5, 1, 0);
    let mut due = runner.take_due_link_events(0);
    runner.sound_keys(&mut due);
    let off_intent = [Some(intent(1, TileTriggerKind::Deactivate))];
    route(&mut runner, vec![off()], &off_intent);
    assert_eq!(runner.held_keys.held_count(), 0, "{:?}", due.tiles);
}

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
    for _ in 0..2 {
        let mut due = runner.take_due_link_events(0);
        runner.sound_keys(&mut due);
    }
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
    for _ in 0..4 {
        let mut due = runner.take_due_link_events(0);
        runner.sound_keys(&mut due);
    }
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

    let mut due = runner.take_due_link_events(0);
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
    super::super::link_routing::drop_due_presses_released_by(&mut due, &step);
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

/// A held Arp lets go of a restamped tile's key on its old pad: the tile's release names the new
/// pad, so the old key would stay down and replay in every later batch.
#[test]
fn restamping_a_tile_lets_a_held_arp_go_of_its_old_pad() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.arp.mode = ArpMode::Up;
    runner.layers[0].link.arp.source = ArpSource::Held;
    let on = [Some(intent(1, TileTriggerKind::Activate))];
    route(&mut runner, vec![held_on()], &on);
    assert_eq!(runner.link_arp.keys[0].len(), 1);

    runner.handle_sample_assignment_grid_press(0, 5, 1, 0);
    let off_intent = [Some(intent(1, TileTriggerKind::Deactivate))];
    route(&mut runner, vec![off()], &off_intent);
    let down = &runner.link_arp.keys[0];
    assert!(down.is_empty(), "{down:?}");
}
