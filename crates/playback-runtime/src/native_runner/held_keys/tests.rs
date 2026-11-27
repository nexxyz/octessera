use super::*;

const SYNTH: u8 = 0;
const HOLD: [NoteBehavior; 2] = [NoteBehavior::Hold, NoteBehavior::Hold];
const ONE_SHOT: [NoteBehavior; 2] = [NoteBehavior::Oneshot, NoteBehavior::Oneshot];

fn press(pitch: u8, note: u8, length_ms: Option<u32>) -> KeyEvent {
    KeyEvent::Press(KeyPress {
        slot: SYNTH,
        pitch,
        sound: Sound::Audio {
            channel: SYNTH,
            note,
            velocity: 100,
        },
        length_ms,
        holds: length_ms.is_none(),
        cuts: true,
        origin: None,
        layer: None,
        queued_at: None,
    })
}

fn release(pitch: u8) -> KeyEvent {
    KeyEvent::Release {
        slot: SYNTH,
        pitch,
        pad: None,
        origin: None,
    }
}

fn play(keys: &mut HeldKeys, events: Vec<KeyEvent>, behaviors: &[NoteBehavior]) -> Vec<String> {
    let mut out = RoutedMusicalEvents::default();
    keys.play(events, behaviors, &mut out);
    out.audio
        .iter()
        .map(|event| match event {
            MusicalEvent::NoteOn { note, .. } => format!("+{note}"),
            MusicalEvent::NoteOff { note, .. } => format!("-{note}"),
            MusicalEvent::Cc { .. } => "c".into(),
        })
        .collect()
}

#[test]
fn a_held_key_struck_again_ends_its_note_before_it_sounds_again() {
    let mut keys = HeldKeys::default();
    assert_eq!(play(&mut keys, vec![press(60, 60, None)], &HOLD), ["+60"]);
    assert_eq!(
        play(&mut keys, vec![press(60, 60, None)], &HOLD),
        ["-60", "+60"]
    );
    assert_eq!(play(&mut keys, vec![release(60)], &HOLD), ["-60"]);
    assert!(play(&mut keys, vec![release(60)], &HOLD).is_empty());
}

#[test]
fn a_one_shot_key_struck_again_only_sounds_again() {
    let mut keys = HeldKeys::default();
    play(&mut keys, vec![press(60, 60, Some(150))], &ONE_SHOT);
    assert_eq!(
        play(&mut keys, vec![press(60, 60, Some(150))], &ONE_SHOT),
        ["+60"]
    );
}

/// A One-Shot key has no clock: its release ends the sound whenever it comes, once.
#[test]
fn a_one_shot_key_release_ends_its_sound_whenever_it_comes() {
    let mut keys = HeldKeys::default();
    play(&mut keys, vec![press(60, 60, Some(150))], &ONE_SHOT);
    assert_eq!(play(&mut keys, vec![release(60)], &ONE_SHOT), ["-60"]);
    assert!(play(&mut keys, vec![release(60)], &ONE_SHOT).is_empty());
}

#[test]
fn a_release_matches_the_key_as_played_whatever_it_sounds_as() {
    let mut keys = HeldKeys::default();
    play(&mut keys, vec![press(60, 62, None)], &HOLD);
    assert!(play(&mut keys, vec![release(62)], &HOLD).is_empty());
    assert_eq!(play(&mut keys, vec![release(60)], &HOLD), ["-62"]);
}

#[test]
fn two_keys_on_one_sound_share_it_until_either_releases() {
    let mut keys = HeldKeys::default();
    play(&mut keys, vec![press(60, 60, None)], &HOLD);
    assert_eq!(
        play(&mut keys, vec![press(58, 60, None)], &HOLD),
        ["-60", "+60"]
    );
    assert_eq!(play(&mut keys, vec![release(58)], &HOLD), ["-60"]);
    assert!(play(&mut keys, vec![release(60)], &HOLD).is_empty());
    assert!(keys.held(SYNTH).is_empty());
}

#[test]
fn a_release_of_all_slots_ends_every_key_once() {
    let mut keys = HeldKeys::default();
    play(
        &mut keys,
        vec![
            press(60, 60, None),
            press(64, 64, None),
            press(58, 60, None),
        ],
        &HOLD,
    );
    assert_eq!(
        play(&mut keys, vec![KeyEvent::ReleaseAll { slots: 1 }], &HOLD),
        ["-60", "-64"]
    );
    assert!(keys.held(SYNTH).is_empty());
}

#[test]
fn a_full_table_lets_go_of_its_oldest_key_for_a_new_one() {
    let mut keys = HeldKeys::default();
    let presses = (0..KEYS_PER_INSTRUMENT as u8)
        .map(|pitch| press(pitch, pitch, None))
        .collect();
    play(&mut keys, presses, &HOLD);
    assert_eq!(play(&mut keys, vec![release(0)], &HOLD), ["-0"]);
    assert_eq!(play(&mut keys, vec![press(0, 0, None)], &HOLD), ["+0"]);
    assert_eq!(
        play(&mut keys, vec![press(100, 100, None)], &HOLD),
        ["-1", "+100"],
        "key 1 is now the oldest, not key 0 in the first slot"
    );
    assert_eq!(keys.held(SYNTH).len(), KEYS_PER_INSTRUMENT);
}

#[test]
fn a_full_table_forgets_its_oldest_one_shot_key_and_lets_its_sound_play_on() {
    let mut keys = HeldKeys::default();
    let presses = (0..KEYS_PER_INSTRUMENT as u8)
        .map(|pitch| press(pitch, pitch, Some(150)))
        .collect();
    play(&mut keys, presses, &ONE_SHOT);
    assert_eq!(
        play(&mut keys, vec![press(100, 100, Some(150))], &ONE_SHOT),
        ["+100"]
    );
    assert!(play(&mut keys, vec![release(0)], &ONE_SHOT).is_empty());
    assert_eq!(play(&mut keys, vec![release(1)], &ONE_SHOT), ["-1"]);
}

/// A key held down outlives newer One-Shot keys when the table is full: the oldest key not held
/// down makes room.
#[test]
fn a_full_table_forgets_a_one_shot_key_before_a_key_held_down() {
    let mut keys = HeldKeys::default();
    let mut presses = vec![press(0, 0, None)];
    presses.extend((1..KEYS_PER_INSTRUMENT as u8).map(|pitch| press(pitch, pitch, Some(150))));
    play(&mut keys, presses, &ONE_SHOT);
    assert_eq!(
        play(&mut keys, vec![press(100, 100, Some(150))], &ONE_SHOT),
        ["+100"]
    );
    assert_eq!(keys.held(SYNTH), [0]);
    assert!(play(&mut keys, vec![release(1)], &ONE_SHOT).is_empty());
    assert_eq!(play(&mut keys, vec![release(0)], &ONE_SHOT), ["-0"]);
}

/// Two slots on one MIDI channel: draining a One-Shot slot's remembered key for C4 leaves the
/// C4 a Hold slot still holds sounding and held.
#[test]
fn a_drain_of_a_remembered_key_leaves_a_shared_voice_held_by_another_slot() {
    let midi_key = |slot: u8, holds: bool| {
        KeyEvent::Press(KeyPress {
            slot,
            pitch: 60,
            sound: Sound::Midi {
                channel: 1,
                note: 60,
                velocity: 100,
            },
            length_ms: (!holds).then_some(150),
            holds,
            cuts: holds,
            origin: None,
            layer: None,
            queued_at: None,
        })
    };
    let behaviors = [NoteBehavior::Oneshot, NoteBehavior::Hold];
    let mut keys = HeldKeys::default();
    let mut out = RoutedMusicalEvents::default();
    keys.play(
        vec![midi_key(0, false), midi_key(1, true)],
        &behaviors,
        &mut out,
    );

    let mut drained = RoutedMusicalEvents::default();
    keys.play(
        vec![KeyEvent::ReleaseAll { slots: 1 }],
        &behaviors,
        &mut drained,
    );
    assert!(drained.midi.is_empty(), "{:?}", drained.midi);
    assert_eq!(keys.held(1), [60]);

    keys.play(
        vec![KeyEvent::ReleaseAll { slots: 2 }],
        &behaviors,
        &mut drained,
    );
    assert_eq!(
        drained.midi,
        [MusicalEvent::NoteOff {
            channel: 1,
            note: 60
        }]
    );
}

/// With Note Off at ignore a release leaves the One-Shot key's sound alone and the key in the
/// table, so a drain still ends the sound.
#[test]
fn an_ignored_release_keeps_the_one_shot_sound_for_a_drain() {
    let mut keys = HeldKeys::default();
    let KeyEvent::Press(mut ignoring) = press(60, 60, None) else {
        unreachable!()
    };
    (ignoring.holds, ignoring.cuts) = (false, false);
    play(&mut keys, vec![KeyEvent::Press(ignoring)], &ONE_SHOT);
    assert!(play(&mut keys, vec![release(60)], &ONE_SHOT).is_empty());
    assert_eq!(
        play(
            &mut keys,
            vec![KeyEvent::ReleaseAll { slots: 1 }],
            &ONE_SHOT
        ),
        ["-60"]
    );
}

/// A press made under One-Shot with its note-offs ignored, landing from a Delay after the slot
/// turned Hold, holds its key until a release, and that release ends its sound: a Hold key always
/// ends at its note-off, or a looping pad would ring on with nothing left to stop it.
#[test]
fn a_one_shot_press_that_lands_on_a_hold_slot_ends_at_its_release() {
    let mut keys = HeldKeys::default();
    let KeyEvent::Press(mut ignoring) = press(60, 60, None) else {
        unreachable!("a press")
    };
    (ignoring.holds, ignoring.cuts) = (false, false);
    assert_eq!(
        play(&mut keys, vec![KeyEvent::Press(ignoring)], &HOLD),
        ["+60"]
    );
    assert_eq!(play(&mut keys, vec![release(60)], &HOLD), ["-60"]);
    assert_eq!(keys.held_count(), 0);
}

/// A held press that lands on a slot gone One-Shot, as one waiting for its Delay while the Note
/// Mode changed, still holds its key; striking a sound another held key plays, it ends that sound
/// first, as a Hold strike does, so the sound never starts twice with one end.
#[test]
fn a_held_press_on_a_one_shot_slot_ends_the_sound_it_strikes_first() {
    let mut keys = HeldKeys::default();
    assert_eq!(
        play(&mut keys, vec![press(60, 60, None)], &ONE_SHOT),
        ["+60"]
    );
    assert_eq!(
        play(&mut keys, vec![press(58, 60, None)], &ONE_SHOT),
        ["-60", "+60"]
    );
    assert_eq!(play(&mut keys, vec![release(58)], &ONE_SHOT), ["-60"]);
    assert_eq!(keys.held_count(), 0);
}
