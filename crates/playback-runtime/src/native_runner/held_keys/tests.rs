use super::*;
use crate::native_runner::link_arp_pool::TurnHolder;
use crate::native_runner::pad::Pad;
use crate::native_runner::player::{ArpTurn, Drain, Spares};
use crate::native_runner::tick_keys::releases_before_presses;
use crate::protocol::{PadEvent, PadHit};
use platform_core::MusicalEvent;

const SYNTH: u8 = 0;

fn key(slot: u8, note: u8, length_ms: Option<u32>) -> KeyPress {
    KeyPress {
        slot,
        note,
        pad: None,
        velocity: 100,
        transpose: 0,
        shift: 0,
        length_ms,
        holds: length_ms.is_none(),
        keyboard: false,
        player: Player::default(),
        turn: None,
    }
}

fn press(pitch: u8, note: u8, length_ms: Option<u32>) -> KeyEvent {
    let sound = Sound::Audio {
        channel: SYNTH,
        note,
        velocity: 100,
    };
    KeyEvent::Press(key(SYNTH, pitch, length_ms), Some(sound))
}

/// A press of `slot`'s C4 on MIDI channel 2, held down or 150 ms long.
fn midi_key(slot: u8, holds: bool) -> KeyEvent {
    let sound = Sound::Midi {
        channel: 1,
        note: 60,
        velocity: 100,
    };
    KeyEvent::Press(key(slot, 60, (!holds).then_some(150)), Some(sound))
}

fn release(note: u8) -> KeyEvent {
    let release = KeyRelease {
        slot: SYNTH,
        note,
        pad: None,
        live: false,
    };
    KeyEvent::Release(release, None)
}

fn drain(slots: u16) -> KeyEvent {
    let drain = Drain {
        layer: 0,
        spares: Spares::Nothing,
    };
    KeyEvent::ReleaseAll {
        slots,
        drain,
        kept: Box::default(),
    }
}

/// Lands a press as it is, its note ended by its release.
fn as_pressed(press: &KeyPress) -> Landed {
    Landed {
        length_ms: press.length_ms,
        holds: press.holds,
        cuts: true,
        gated: false,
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
    keys.play(events, land, |_, _| false, &mut out);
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
    assert_eq!(play(&mut keys, vec![drain(1)]), ["-60", "-64"]);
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
    let mut keys = HeldKeys::default();
    let mut out = RoutedMusicalEvents::default();
    keys.play(
        vec![midi_key(0, false), midi_key(1, true)],
        ignoring_releases,
        |_, _| false,
        &mut out,
    );

    let mut drained = RoutedMusicalEvents::default();
    keys.play(
        vec![drain(1)],
        ignoring_releases,
        |_, _| false,
        &mut drained,
    );
    assert!(drained.midi.is_empty(), "{:?}", drained.midi);
    assert_eq!(keys.held(1), [60]);

    keys.play(
        vec![drain(2)],
        ignoring_releases,
        |_, _| false,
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
    let KeyEvent::Press(mut ignoring, sound) = press(60, 60, None) else {
        unreachable!()
    };
    ignoring.holds = false;
    play_landed(
        &mut keys,
        vec![KeyEvent::Press(ignoring, sound)],
        ignoring_releases,
    );
    assert!(play(&mut keys, vec![release(60)]).is_empty());
    assert_eq!(play(&mut keys, vec![drain(1)]), ["-60"]);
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
    let mut keys = HeldKeys::default();
    let mut out = RoutedMusicalEvents::default();
    keys.play(
        vec![midi_key(1, false), midi_key(0, true)],
        ignoring_releases,
        |_, _| false,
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

/// Two lanes' turns on one sound: a lane's release ends it only while the lane struck it last,
/// whatever note the other struck it with, and never the other's.
#[test]
fn a_turns_release_ends_its_own_sound_unless_another_struck_it_since() {
    let turn = |lane| ArpTurn {
        layer: 0,
        holder: TurnHolder::Lane(lane),
        finger: None,
    };
    let struck = |lane, note| {
        let KeyEvent::Press(key, sound) = press(note, 60, Some(150)) else {
            unreachable!("a press");
        };
        let key = KeyPress {
            turn: Some(turn(lane)),
            ..key
        };
        KeyEvent::Press(key, sound)
    };
    let let_go = |lane, note| KeyEvent::ReleaseTurns {
        slot: SYNTH,
        note,
        turn: turn(lane),
    };
    for other in [60, 58] {
        let mut keys = HeldKeys::default();
        play(&mut keys, vec![struck(2, 60), struck(5, other)]);
        assert!(play(&mut keys, vec![let_go(2, 60)]).is_empty(), "{other}");
        assert_eq!(play(&mut keys, vec![let_go(5, other)]), ["-60"], "{other}");

        play(&mut keys, vec![struck(2, 60)]);
        assert!(play(&mut keys, vec![let_go(5, 60)]).is_empty(), "{other}");
        assert_eq!(play(&mut keys, vec![let_go(2, 60)]), ["-60"], "{other}");
    }
}

/// A turn moves to another pad on the tick its release lands: the release goes first, so it ends the
/// pad struck before and leaves the new strike.
#[test]
fn a_turns_release_on_the_tick_of_its_next_strike_ends_only_the_pad_before() {
    let turn = ArpTurn {
        layer: 0,
        holder: TurnHolder::Lane(2),
        finger: None,
    };
    let struck = |pad: u8| {
        let hit = PadHit {
            instrument_slot: SYNTH,
            voice: 0,
            pad,
            pitch_cents: 0,
            velocity: 100,
            length_ms: None,
            midi_note: 60,
        };
        let press = KeyPress {
            pad: Some(Pad::of_tile(usize::from(pad), 0)),
            turn: Some(turn),
            ..key(SYNTH, 60, Some(150))
        };
        KeyEvent::Press(press, Some(Sound::Sample(hit)))
    };
    let let_go = KeyEvent::ReleaseTurns {
        slot: SYNTH,
        note: 60,
        turn,
    };
    let mut keys = HeldKeys::default();
    let mut heard = |mut events: Vec<KeyEvent>| {
        releases_before_presses(&mut events);
        let mut out = RoutedMusicalEvents::default();
        keys.play(events, as_pressed, |_, _| false, &mut out);
        let pads = out.pads.iter().map(|event| match event {
            PadEvent::Hit(hit) => format!("+{}", hit.pad),
            PadEvent::Release { pad, .. } => format!("-{pad}"),
        });
        pads.collect::<Vec<_>>()
    };
    assert_eq!(heard(vec![struck(1)]), ["+1"]);
    assert_eq!(heard(vec![struck(2), let_go.clone()]), ["-1", "+2"]);
    assert_eq!(heard(vec![let_go]), ["-2"]);
}
