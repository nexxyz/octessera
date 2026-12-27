use super::super::algorithm::LinkRoutingInput;
use super::*;
use platform_core::TileTriggerKind;

pub(super) fn intent(x: usize, kind: TileTriggerKind) -> platform_core::TileTriggerIntent {
    platform_core::TileTriggerIntent {
        x,
        y: 0,
        degree: 0,
        kind,
        intensity: platform_core::DEFAULT_TILE_INTENSITY,
    }
}

pub(super) fn held_on() -> MusicalEvent {
    MusicalEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
        duration_ms: None,
    }
}

pub(super) fn off() -> MusicalEvent {
    MusicalEvent::NoteOff {
        channel: 0,
        note: 60,
    }
}

pub(super) fn sampler_runner(note_behavior: &str) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.layers[0].link.change_at = ChangeAt::Step;
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.instruments[0].kind = InstrumentType::Sampler;
    runner.instruments[0].note_behavior = NoteBehavior::from_wire_name(note_behavior).unwrap();
    runner.instruments[0].sample_assignments = [(1, 2), (2, 2), (3, 2)]
        .into_iter()
        .map(|(x, sample_slot)| NativePadAssignment {
            pad: Pad::of_tile(x, 0),
            voice: sample_slot,
            level: None,
            tune_semis: x as i8,
            tune_cents: 0,
        })
        .collect();
    runner
}

pub(super) fn route(
    runner: &mut NativeRunner,
    events: Vec<MusicalEvent>,
    intents: &[Option<platform_core::TileTriggerIntent>],
) -> Vec<PadEvent> {
    let mut routed = runner
        .route_outside_step(
            0,
            LinkRoutingInput {
                events,
                event_intents: intents,
                transpose_offset: 0,
            },
        )
        .unwrap();
    runner.sound_keys(&mut routed);
    routed.pads
}

/// Each event's pad, and whether it hits it.
fn tiles(events: &[PadEvent]) -> Vec<(u8, bool)> {
    events
        .iter()
        .map(|event| match event {
            PadEvent::Hit(hit) => (hit.pad, true),
            PadEvent::Release { pad, .. } => (*pad, false),
        })
        .collect()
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
    assert_eq!(tiles(&started), [(1, true)]);
    let released = route(
        &mut runner,
        vec![off()],
        &[Some(intent(2, TileTriggerKind::Deactivate))],
    );
    assert_eq!(tiles(&released), [(1, false)]);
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
    assert_eq!(tiles(&released), [(2, false)]);
    assert!(route(&mut runner, vec![off()], &[None]).is_empty());
}

/// A Retrig repeats a held press like any other, each repeat striking its key again.
#[test]
fn held_tiles_retrigger_and_an_arp_passes_tile_releases_on() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.stamp_every_tile("0", 2);
    route(
        &mut runner,
        vec![held_on()],
        &[Some(intent(1, TileTriggerKind::Activate))],
    );
    let repeats = land_waiting(&mut runner, 0);
    assert_eq!(repeats.len(), 2);
    for landed in repeats {
        assert_eq!(landed.presses().count(), 1);
    }
    assert!(land_waiting(&mut runner, 0).is_empty());

    runner.layers[0].link.arp.mode = ArpMode::Up;
    let released = route(
        &mut runner,
        vec![off()],
        &[Some(intent(1, TileTriggerKind::Deactivate))],
    );
    assert_eq!(
        tiles(&released),
        [(1, false)],
        "the looping sample ends with its tile"
    );
}

#[test]
fn layer_drain_releases_held_and_still_sounding_one_shot_tiles() {
    for (behavior, expected_releases) in [("oneshot", 1), ("hold", 1)] {
        let mut runner = sampler_runner(behavior);
        device_input(&mut runner, json!({ "type": "grid_press", "x": 1, "y": 0 }));
        runner.display.ui.combined_modifier_held = true;
        let drained = device_input(&mut runner, json!({ "type": "grid_press", "x": 0, "y": 0 }));
        let releases = pad_releases(&drained).len();
        assert_eq!(releases, expected_releases, "{behavior}");
    }
}

/// On a Sampler a key is its pitch on one sample pad: tile 3's Off, on another sample, spares the
/// One-Shot sample tile 1 still plays on that pitch.
#[test]
fn a_one_shot_sampler_tiles_off_spares_another_lit_tile_on_its_pitch() {
    let mut runner = sampler_runner("oneshot");
    runner.instruments[0].sample_assignments[2].voice = 5;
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
        assignment.voice = index;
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
    assert_eq!(tiles(&started), [(1, true), (2, true), (3, true)]);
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
    let old_pad = started[0].hit().unwrap().voice;

    runner.handle_sample_assignment_grid_press(0, 5, 1, 0);
    let restamped = runner.messages_without_snapshot().unwrap();
    assert_eq!(pad_releases(&restamped), [(old_pad, 1)]);
    assert!(pad_hits(&restamped).is_empty());
    assert_eq!(runner.held_keys.held_count(), 0);

    let again = route(
        &mut runner,
        vec![held_on()],
        &[Some(intent(1, TileTriggerKind::Activate))],
    );
    assert_eq!(again[0].hit().unwrap().voice, 5);
    let released = route(
        &mut runner,
        vec![off()],
        &[Some(intent(1, TileTriggerKind::Deactivate))],
    );
    assert!(matches!(released[..], [PadEvent::Release { voice: 5, .. }]));
}

/// Restamping a tile whose held press still waits for its Delay Stamp drops that press: it would
/// start the old pad after the restamp, where the tile's Off, now on the new pad, cannot end it.
#[test]
fn restamping_a_tile_drops_its_held_press_waiting_for_its_delay() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.stamp_every_tile("1/2", 0);
    let on = [Some(intent(1, TileTriggerKind::Activate))];
    assert!(route(&mut runner, vec![held_on()], &on).is_empty());

    runner.handle_sample_assignment_grid_press(0, 5, 1, 0);
    let mut due = land_all(&mut runner, 0);
    runner.sound_keys(&mut due);
    let off_intent = [Some(intent(1, TileTriggerKind::Deactivate))];
    route(&mut runner, vec![off()], &off_intent);
    assert_eq!(runner.held_keys.held_count(), 0, "{:?}", due.pads);
}

/// A One-Shot press that ignores note-offs, still waiting for its Delay Stamp when the slot turns
/// Hold, lands as a held key; restamping its tile meanwhile drops it all the same, or it would
/// start the old pad where the tile's Off, on the new pad, cannot end it.
#[test]
fn restamping_drops_a_waiting_one_shot_press_that_would_land_on_a_hold_slot() {
    let mut runner = sampler_runner("oneshot");
    runner.instruments[0].note_off_cuts = false;
    runner.layers[0].link.stamp_every_tile("1/2", 0);
    let on = [Some(intent(1, TileTriggerKind::Activate))];
    assert!(route(&mut runner, vec![held_on()], &on).is_empty());
    runner.instruments[0].note_behavior = NoteBehavior::Hold;

    runner.handle_sample_assignment_grid_press(0, 5, 1, 0);
    let mut due = land_all(&mut runner, 0);
    runner.sound_keys(&mut due);
    let off_intent = [Some(intent(1, TileTriggerKind::Deactivate))];
    route(&mut runner, vec![off()], &off_intent);
    assert_eq!(runner.held_keys.held_count(), 0, "{:?}", due.pads);
}

/// Restamping a tile drops its keys on the old pad from the Arp pool: the tile's release names
/// the new pad, so a key on the old one could never leave.
#[test]
fn restamping_a_tile_drops_its_arp_turns_on_the_old_pad() {
    let mut runner = sampler_runner("hold");
    runner.layers[0].link.arp.mode = ArpMode::Up;
    let mut second = held_on();
    if let MusicalEvent::NoteOn { note, .. } = &mut second {
        *note = 62;
    }
    let on = [
        Some(intent(1, TileTriggerKind::Activate)),
        Some(intent(2, TileTriggerKind::Activate)),
    ];
    route(&mut runner, vec![held_on(), second], &on);
    assert_eq!(arp_pool_keys(&runner, 0).len(), 2);

    runner.handle_sample_assignment_grid_press(0, 5, 2, 0);
    assert!(arp_pool_keys(&runner, 0).is_empty());
}
