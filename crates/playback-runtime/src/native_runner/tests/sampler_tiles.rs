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
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.wait_a_step_before_the_first();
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
    let later = [Some(intent(2, TileTriggerKind::Deactivate))];
    assert!(route(&mut runner, vec![off()], &later).is_empty());
}

/// A Retrig repeats a held press like any other, each repeat striking its key again.
#[test]
fn held_tiles_retrigger() {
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

/// A held press still waiting for its Delay Stamp when its pad gets another sample plays that
/// sample, and the tile's Off ends it, also when the slot turned from One-Shot to Hold meanwhile.
#[test]
fn a_press_waiting_for_its_delay_plays_the_new_sample_until_its_off() {
    for note_behavior in ["hold", "oneshot"] {
        let mut runner = sampler_runner(note_behavior);
        runner.instruments[0].note_off_cuts = false;
        runner.layers[0].link.stamp_every_tile("1/2", 0);
        let on = [Some(intent(1, TileTriggerKind::Activate))];
        assert!(route(&mut runner, vec![held_on()], &on).is_empty());
        runner.instruments[0].note_behavior = NoteBehavior::Hold;

        runner.handle_sample_assignment_grid_press(0, 5, 1, 0);
        let mut due = land_all(&mut runner, 0);
        runner.sound_keys(&mut due);
        assert_eq!(
            due.pad_hits()
                .iter()
                .map(|hit| hit.voice)
                .collect::<Vec<_>>(),
            [5]
        );
        assert_eq!(runner.held_keys.held_count(), 1);
        let off_intent = [Some(intent(1, TileTriggerKind::Deactivate))];
        route(&mut runner, vec![off()], &off_intent);
        let mut ended = land_all(&mut runner, 0);
        runner.sound_keys(&mut ended);
        assert_eq!(
            runner.held_keys.held_count(),
            0,
            "{note_behavior}: {:?}",
            ended.pads
        );
    }
}

/// A pad assigned another sample, or its first one, under a finger: the sample it rang ends at
/// once, and the finger-up ends nothing of another finger that plays the new sample on the same
/// note. The pad's next press lets go again.
#[test]
fn a_finger_up_from_a_reassigned_pad_ends_no_other_fingers_note() {
    for (kind, note_behavior) in [
        (InstrumentType::Sampler, "hold"),
        (InstrumentType::Sampler, "oneshot"),
        (InstrumentType::Drum, "oneshot"),
    ] {
        for before in [Some(1), None] {
            let at = format!("{kind:?} {note_behavior} {before:?}");
            let mut runner = sampler_runner(note_behavior);
            runner.instruments[0].kind = kind;
            runner.instruments[0].note_off_cuts = true;
            runner.instruments[0].sample_assignments.clear();
            let assign = |runner: &mut NativeRunner, x: usize, voice: u8| {
                match kind {
                    InstrumentType::Drum => {
                        runner.handle_drum_assignment_grid_press(0, voice, x, 0)
                    }
                    _ => runner.handle_sample_assignment_grid_press(0, voice.into(), x, 0),
                }
                pad_releases(&runner.messages_without_snapshot().unwrap())
            };
            if let Some(voice) = before {
                assign(&mut runner, 1, voice);
            }
            assign(&mut runner, 3, 2);
            let finger = |runner: &mut NativeRunner, kind: &str, x: usize| {
                let input = json!({ "type": format!("grid_{kind}"), "x": x, "y": 0 });
                pad_releases(&device_input(runner, input))
            };
            finger(&mut runner, "press", 1);
            finger(&mut runner, "press", 3);
            let cut = assign(&mut runner, 1, 2);
            assert_eq!(cut, before.map(|voice| (voice, 1)).as_slice(), "{at}");
            assert_eq!(finger(&mut runner, "release", 1), [], "{at}");
            assert_eq!(finger(&mut runner, "release", 3), [(2, 3)], "{at}");
            finger(&mut runner, "press", 1);
            assert_eq!(finger(&mut runner, "release", 1), [(2, 1)], "{at}");
        }
    }
}
