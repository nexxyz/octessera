//! What a pressed key sounds as on its instrument, as the instrument is when the key lands: Synth,
//! FM, Plucked and MIDI Inst. play its note, Sampler, Drum and MIDI Drum its pad.

use super::held_keys::{KeyEvent, KeyPress, KeyRelease, Sound};
use super::midi_note_sound::{drum_voice_for_note, keyboard_sound};
use super::note_gate::gates_turns;
use super::pad_hits::{drum_pad_hit, pad_assignment, sampler_pad_hit, velocity_against_base};
use super::tick_keys::drop_presses;
use super::{InstrumentType, NativeInstrumentSlot, NativeRunner};
use platform_core::{MusicalEvent, INSTRUMENT_COUNT};

impl NativeRunner {
    /// Lands `keys` on the instruments as they are now, so an edit reaches every note still to
    /// come.
    pub(super) fn land_keys(&self, keys: &mut Vec<KeyEvent>) {
        let muted = (0..INSTRUMENT_COUNT)
            .filter(|index| self.instrument_muted(*index))
            .fold(0_u16, |mask, index| mask | 1 << index);
        land_keys_on(&self.instruments, muted, keys);
    }
}

/// Works out what each press of `keys` sounds as and which voice each release lets go of. A press
/// that sounds nothing, as on an empty pad or a MIDI slot in the bit mask `muted`, goes with its
/// tile's lane values, and so do the release of an empty pad and that of an Arp's turns that end by
/// their Gate.
pub(super) fn land_keys_on(
    instruments: &[NativeInstrumentSlot],
    muted: u16,
    keys: &mut Vec<KeyEvent>,
) {
    let mut silent = false;
    for event in keys.iter_mut() {
        match event {
            KeyEvent::Press(press, sound) if sound.is_none() => {
                *sound = sound_of(instruments, press).filter(|sound| {
                    !matches!(sound, Sound::Midi { .. }) || muted >> press.slot & 1 == 0
                });
                *press = KeyPress {
                    note: played_key(instruments, press),
                    shift: 0,
                    ..*press
                };
                silent |= sound.is_none();
            }
            KeyEvent::Release(release, voice) => match released_voice(instruments, release) {
                Some(on) => *voice = on,
                None => silent = true,
            },
            KeyEvent::ReleaseTurns(release) => silent |= !ends_turns(instruments, release),
            _ => {}
        }
    }
    if silent {
        drop_presses(keys, KeyEvent::is_control, |event| match event {
            KeyEvent::Press(_, sound) => sound.is_none(),
            KeyEvent::Release(release, _) => released_voice(instruments, release).is_none(),
            KeyEvent::ReleaseTurns(release) => !ends_turns(instruments, release),
            _ => false,
        });
    }
}

/// What `press` sounds as; None when its instrument plays nothing for it: an unassigned pad, a
/// Drum or MIDI Drum key with no pad, or an Off MIDI Inst. or MIDI Drum. A Sampler plays a key
/// with no pad as the sample slot its note names.
pub(super) fn sound_of(instruments: &[NativeInstrumentSlot], press: &KeyPress) -> Option<Sound> {
    let KeyPress {
        slot,
        note,
        pad,
        velocity,
        transpose,
        shift,
        ..
    } = *press;
    let as_played = Sound::Audio {
        channel: slot,
        note,
        velocity,
    };
    let Some(instrument) = instruments.get(usize::from(slot)) else {
        return pad.is_none().then_some(as_played);
    };
    let mut sound = if press.keyboard {
        keyboard_sound(instrument, press)?
    } else {
        let link_note = Some(shifted(note, shift));
        match instrument.kind {
            InstrumentType::Synth | InstrumentType::Fm | InstrumentType::Pluck => Sound::Audio {
                channel: slot,
                note: press.transposed_note(),
                velocity,
            },
            InstrumentType::Midi => Sound::Midi {
                channel: instrument.midi_output_channel()?,
                note: press.transposed_note(),
                velocity: velocity_against_base(instrument.midi_velocity, velocity),
            },
            InstrumentType::MidiDrum => match instrument.midi_drum_note_on(pad?)? {
                MusicalEvent::NoteOn {
                    channel,
                    note,
                    velocity: pad_velocity,
                    ..
                } => Sound::Midi {
                    channel,
                    note,
                    velocity: velocity_against_base(pad_velocity, velocity),
                },
                _ => return None,
            },
            InstrumentType::Drum => {
                let hit = drum_pad_hit(instrument, slot, pad?, velocity, transpose, link_note);
                Sound::Drum(hit?)
            }
            InstrumentType::Sampler => match pad {
                Some(pad) => {
                    let hit =
                        sampler_pad_hit(instrument, slot, pad, velocity, transpose, link_note);
                    Sound::Sample(hit?)
                }
                None => as_played,
            },
            InstrumentType::None => Sound::Audio {
                channel: slot,
                note: shifted(note, shift),
                velocity,
            },
        }
    };
    sound.shape_velocity(instrument.velocity_shape);
    Some(sound)
}

impl KeyPress {
    /// The note a pitched instrument plays: under Play Transpose, then as far off it as an Arp
    /// turn plays it, each kept to notes 0..=127.
    pub(super) fn transposed_note(&self) -> u8 {
        shifted(shifted(self.note, self.transpose), self.shift)
    }
}

/// The note that names the key `press` puts down: an Arp turn off its key's note presses the key of
/// the note it plays, but on a slot that plays pads the pad's own, whose release ends it.
fn played_key(instruments: &[NativeInstrumentSlot], press: &KeyPress) -> u8 {
    if plays_pads(instruments, press.slot) {
        press.note
    } else {
        shifted(press.note, press.shift)
    }
}

/// Whether `release`, of a key an Arp struck turns of, ends the turn still sounding.
fn ends_turns(instruments: &[NativeInstrumentSlot], release: &KeyRelease) -> bool {
    (instruments.get(usize::from(release.slot)))
        .is_some_and(|instrument| !gates_turns(instrument, release.pad))
}

pub(super) fn plays_pads(instruments: &[NativeInstrumentSlot], slot: u8) -> bool {
    (instruments.get(usize::from(slot))).is_some_and(|instrument| instrument.kind.plays_pads())
}

pub(super) fn shifted(note: u8, semitones: i8) -> u8 {
    note.saturating_add_signed(semitones).min(127)
}

/// Whether `release` lets up the key of this slot, note and pad voice.
pub(super) fn lets_up(
    instruments: &[NativeInstrumentSlot],
    release: &KeyRelease,
    (slot, note, voice): (u8, u8, Option<u8>),
) -> bool {
    (release.slot, release.note) == (slot, note)
        && released_voice(instruments, release)
            .is_some_and(|released| released.is_none_or(|on| voice == Some(on)))
}

/// The voice `release` lets go of: on a Drum or Sampler the one assigned to its pad, or none at
/// all (the outer None) on an unassigned pad, and for a Drum key on no pad the voice of its General
/// MIDI note; every voice of its key on other slots and for a Sampler key on no pad.
pub(super) fn released_voice(
    instruments: &[NativeInstrumentSlot],
    release: &KeyRelease,
) -> Option<Option<u8>> {
    let Some(slot) = instruments.get(usize::from(release.slot)) else {
        return Some(None);
    };
    match (slot.kind, release.pad) {
        (InstrumentType::Drum | InstrumentType::Sampler, Some(pad)) => {
            pad_assignment(slot, pad).map(|assignment| Some(assignment.voice as u8))
        }
        (InstrumentType::Drum, None) => Some(drum_voice_for_note(&slot.drum_config, release.note)),
        _ => Some(None),
    }
}
