use super::*;
use platform_core::MusicalEvent;

const SYNTH: u8 = 0;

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
        lane_source: None,
        origin: None,
        keyboard: None,
        arp_gap: None,
        layer: None,
        live: false,
    })
}

fn release(pitch: u8) -> KeyEvent {
    KeyEvent::release(SYNTH, pitch, None)
}

/// Lands a press as it is, its note ended by its release.
fn as_pressed(press: &KeyPress) -> Landed {
    Landed {
        length_ms: press.length_ms,
        holds: press.holds,
        cuts: true,
    }
}

/// Lands a press as it is, on an instrument that ignores the release of a key not held down.
fn ignoring_releases(press: &KeyPress) -> Landed {
    Landed {
        cuts: press.holds,
        ..as_pressed(press)
    }
}

fn play(keys: &mut HeldKeys, events: Vec<KeyEvent>) -> Vec<String> {
    play_landed(keys, events, as_pressed)
}

fn play_landed(
    keys: &mut HeldKeys,
    events: Vec<KeyEvent>,
    land: impl Fn(&KeyPress) -> Landed,
) -> Vec<String> {
    let mut out = RoutedMusicalEvents::default();
    keys.play(events, land, |_, _, _| false, &mut out);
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
    assert_eq!(play(&mut keys, vec![press(60, 60, None)]), ["+60"]);
    assert_eq!(play(&mut keys, vec![press(60, 60, None)]), ["-60", "+60"]);
    assert_eq!(play(&mut keys, vec![release(60)]), ["-60"]);
    assert!(play(&mut keys, vec![release(60)]).is_empty());
}

#[test]
fn a_one_shot_key_struck_again_only_sounds_again() {
    let mut keys = HeldKeys::default();
    play(&mut keys, vec![press(60, 60, Some(150))]);
    assert_eq!(play(&mut keys, vec![press(60, 60, Some(150))]), ["+60"]);
}

/// A One-Shot key has no clock: its release ends the sound whenever it comes, once.
#[test]
fn a_one_shot_key_release_ends_its_sound_whenever_it_comes() {
    let mut keys = HeldKeys::default();
    play(&mut keys, vec![press(60, 60, Some(150))]);
    assert_eq!(play(&mut keys, vec![release(60)]), ["-60"]);
    assert!(play(&mut keys, vec![release(60)]).is_empty());
}

#[test]
fn a_release_matches_the_key_as_played_whatever_it_sounds_as() {
    let mut keys = HeldKeys::default();
    play(&mut keys, vec![press(60, 62, None)]);
    assert!(play(&mut keys, vec![release(62)]).is_empty());
    assert_eq!(play(&mut keys, vec![release(60)]), ["-62"]);
}

#[test]
fn two_keys_on_one_sound_share_it_until_either_releases() {
    let mut keys = HeldKeys::default();
    play(&mut keys, vec![press(60, 60, None)]);
    assert_eq!(play(&mut keys, vec![press(58, 60, None)]), ["-60", "+60"]);
    assert_eq!(play(&mut keys, vec![release(58)]), ["-60"]);
    assert!(play(&mut keys, vec![release(60)]).is_empty());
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
    );
    assert_eq!(
        play(
            &mut keys,
            vec![KeyEvent::ReleaseAll {
                slots: 1,
                layer: 0,
                spares: Spares::Nothing
            }]
        ),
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
    play(&mut keys, presses);
    assert_eq!(play(&mut keys, vec![release(0)]), ["-0"]);
    assert_eq!(play(&mut keys, vec![press(0, 0, None)]), ["+0"]);
    assert_eq!(
        play(&mut keys, vec![press(100, 100, None)]),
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
    play(&mut keys, presses);
    assert_eq!(play(&mut keys, vec![press(100, 100, Some(150))]), ["+100"]);
    assert!(play(&mut keys, vec![release(0)]).is_empty());
    assert_eq!(play(&mut keys, vec![release(1)]), ["-1"]);
}

/// A key held down outlives newer One-Shot keys when the table is full: the oldest key not held
/// down makes room.
#[test]
fn a_full_table_forgets_a_one_shot_key_before_a_key_held_down() {
    let mut keys = HeldKeys::default();
    let mut presses = vec![press(0, 0, None)];
    presses.extend((1..KEYS_PER_INSTRUMENT as u8).map(|pitch| press(pitch, pitch, Some(150))));
    play(&mut keys, presses);
    assert_eq!(play(&mut keys, vec![press(100, 100, Some(150))]), ["+100"]);
    assert_eq!(keys.held(SYNTH), [0]);
    assert!(play(&mut keys, vec![release(1)]).is_empty());
    assert_eq!(play(&mut keys, vec![release(0)]), ["-0"]);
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
            lane_source: None,
            origin: None,
            keyboard: None,
            arp_gap: None,
            layer: None,
            live: false,
        })
    };
    let mut keys = HeldKeys::default();
    let mut out = RoutedMusicalEvents::default();
    keys.play(
        vec![midi_key(0, false), midi_key(1, true)],
        ignoring_releases,
        |_, _, _| false,
        &mut out,
    );

    let mut drained = RoutedMusicalEvents::default();
    keys.play(
        vec![KeyEvent::ReleaseAll {
            slots: 1,
            layer: 0,
            spares: Spares::Nothing,
        }],
        ignoring_releases,
        |_, _, _| false,
        &mut drained,
    );
    assert!(drained.midi.is_empty(), "{:?}", drained.midi);
    assert_eq!(keys.held(1), [60]);

    keys.play(
        vec![KeyEvent::ReleaseAll {
            slots: 2,
            layer: 0,
            spares: Spares::Nothing,
        }],
        ignoring_releases,
        |_, _, _| false,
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
    ignoring.holds = false;
    play_landed(
        &mut keys,
        vec![KeyEvent::Press(ignoring)],
        ignoring_releases,
    );
    assert!(play(&mut keys, vec![release(60)]).is_empty());
    assert_eq!(
        play(
            &mut keys,
            vec![KeyEvent::ReleaseAll {
                slots: 1,
                layer: 0,
                spares: Spares::Nothing
            }]
        ),
        ["-60"]
    );
}

/// A held press that lands on a slot gone One-Shot, as one waiting for its Delay while the Note
/// Mode changed, still holds its key; striking a sound another held key plays, it ends that sound
/// first, as a Hold strike does, so the sound never starts twice with one end.
#[test]
fn a_held_press_on_a_one_shot_slot_ends_the_sound_it_strikes_first() {
    let mut keys = HeldKeys::default();
    assert_eq!(play(&mut keys, vec![press(60, 60, None)]), ["+60"]);
    assert_eq!(play(&mut keys, vec![press(58, 60, None)]), ["-60", "+60"]);
    assert_eq!(play(&mut keys, vec![release(58)]), ["-60"]);
    assert_eq!(keys.held_count(), 0);
}

/// Two slots on one MIDI channel: a drain that keeps a One-Shot slot's live key, its Note Off at
/// ignore, still ends the C4 a Hold slot's step holds there, as nothing else would.
#[test]
fn a_drain_keeping_a_one_shot_live_key_ends_a_held_key_on_its_voice() {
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
            lane_source: None,
            origin: None,
            keyboard: None,
            arp_gap: None,
            layer: None,
            live: !holds,
        })
    };
    let mut keys = HeldKeys::default();
    let mut out = RoutedMusicalEvents::default();
    keys.play(
        vec![midi_key(1, false), midi_key(0, true)],
        ignoring_releases,
        |_, _, _| false,
        &mut out,
    );

    let mut drained = RoutedMusicalEvents::default();
    keys.release_all_but(|slot, _, _| slot == 1, &mut drained);
    assert_eq!(
        drained.midi,
        [MusicalEvent::NoteOff {
            channel: 1,
            note: 60
        }]
    );
    assert_eq!(keys.held_count(), 0);
}
