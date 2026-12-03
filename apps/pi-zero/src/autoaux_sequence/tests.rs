use super::{AutoAuxAction, AutoAuxSequence, BASELINE, PLATEAU, RAPID, TURN_INTERVAL};
use playback_runtime::RuntimeStoreResult;
use std::time::{Duration, Instant};

#[test]
fn fixed_autoaux_sequence_emits_one_turn_per_due_tick() {
    let started = Instant::now();
    let mut sequence = AutoAuxSequence::new(started);

    assert_eq!(
        sequence.next_action(started + BASELINE - Duration::from_millis(1)),
        Ok(AutoAuxAction::None)
    );
    let first_turn = started + BASELINE;
    assert_eq!(sequence.next_action(first_turn), Ok(AutoAuxAction::Turn(1)));
    assert_eq!(sequence.aux_turns, 0);
    sequence.turn_issued(first_turn, None);
    assert_eq!(sequence.aux_turns, 1);

    let second_turn = first_turn + PLATEAU;
    assert_eq!(
        sequence.next_action(second_turn),
        Ok(AutoAuxAction::Turn(1))
    );
    sequence.turn_issued(second_turn, None);
    let rapid_started = second_turn + PLATEAU;
    assert_eq!(sequence.next_action(rapid_started), Ok(AutoAuxAction::None));
    assert_eq!(
        sequence.next_action(rapid_started + TURN_INTERVAL * 2),
        Ok(AutoAuxAction::Turn(-1))
    );
    sequence.turn_issued(rapid_started + TURN_INTERVAL * 2, None);
    assert_eq!(sequence.aux_turns, 3);
    assert_eq!(sequence.rapid_turns, 1);
    assert_eq!(
        sequence.next_action(rapid_started + TURN_INTERVAL * 2),
        Ok(AutoAuxAction::None)
    );
    assert_eq!(
        sequence.next_action(rapid_started + RAPID),
        Ok(AutoAuxAction::None)
    );
    assert_eq!(sequence.missed_turns, 186);
}

#[test]
fn final_save_evidence_must_match_the_requested_revision() {
    let started = Instant::now();
    let mut sequence = AutoAuxSequence::new(started);
    sequence.phase = super::Phase::AwaitSave { started };
    sequence.final_revision = Some(17);
    let wrong_revision = RuntimeStoreResult::Identified {
        result: Box::new(RuntimeStoreResult::SaveDefaultResult {
            ok: true,
            is_auto: Some(true),
        }),
        request_id: "wrong-revision".into(),
        revision: Some(16),
    };
    sequence
        .accept_store_result(&wrong_revision, started + Duration::from_secs(1))
        .unwrap();
    assert!(sequence.save_completion.is_none());

    let matching_revision = RuntimeStoreResult::Identified {
        result: Box::new(RuntimeStoreResult::SaveDefaultResult {
            ok: true,
            is_auto: Some(true),
        }),
        request_id: "matching-revision".into(),
        revision: Some(17),
    };
    sequence
        .accept_store_result(&matching_revision, started + Duration::from_secs(2))
        .unwrap();
    assert_eq!(
        sequence.save_completion,
        Some(("matching-revision".into(), Duration::from_secs(2)))
    );
}

#[test]
fn a_final_save_finished_during_the_burst_counts_until_the_next_turn() {
    let started = Instant::now();
    let mut sequence = AutoAuxSequence::new(started);
    sequence.phase = super::Phase::Rapid {
        started,
        next_turn: started,
        delta: -1,
    };
    sequence.turn_issued(started, Some(17));
    let saved = RuntimeStoreResult::Identified {
        result: Box::new(RuntimeStoreResult::SaveDefaultResult {
            ok: true,
            is_auto: Some(true),
        }),
        request_id: "saved-in-burst".into(),
        revision: Some(17),
    };
    sequence.accept_store_result(&saved, started).unwrap();
    assert_eq!(
        sequence.save_completion,
        Some(("saved-in-burst".into(), Duration::ZERO))
    );
    sequence.turn_issued(started, Some(18));
    assert_eq!(sequence.final_revision, Some(18));
    assert!(sequence.save_completion.is_none());
}
