//! The keys each instrument holds, the one record of what sounds. A source's note-on presses a
//! key, the pitch it played before Play Transpose, and its note-off releases it, from any source;
//! each held key keeps the voice it sounds, so its release ends exactly that voice. A press of a
//! held key strikes it again, and a key nothing releases keeps sounding. A One-Shot key sounds
//! once and stays in the table only so that a note-off or a drain can still end its sound; an
//! ignored note-off leaves it there, until a drain, a new strike or a full table forgets it.

use super::modulation::sampler::tile_release;
use super::modulation::RoutedMusicalEvents;
use crate::protocol::TileHit;
use platform_core::{MusicalEvent, INSTRUMENT_COUNT};

const KEYS_PER_INSTRUMENT: usize = 64;

/// What a pressed key sounds as on its instrument.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::native_runner) enum Sound {
    Audio { channel: u8, note: u8, velocity: u8 },
    Midi { channel: u8, note: u8, velocity: u8 },
    Drum(TileHit),
    Sample(TileHit),
}

/// The voice a sound plays: two keys with one voice share it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Voice {
    Audio(u8, u8),
    Midi(u8, u8),
    Tile(u8, u8, u8),
}

impl Sound {
    fn voice(&self) -> Voice {
        match self {
            Self::Audio { channel, note, .. } => Voice::Audio(*channel, *note),
            Self::Midi { channel, note, .. } => Voice::Midi(*channel, *note),
            Self::Drum(hit) | Self::Sample(hit) => {
                Voice::Tile(hit.instrument_slot, hit.voice, hit.tile)
            }
        }
    }

    pub(in crate::native_runner) fn velocity(&self) -> u8 {
        match self {
            Self::Audio { velocity, .. } | Self::Midi { velocity, .. } => *velocity,
            Self::Drum(hit) | Self::Sample(hit) => hit.velocity,
        }
    }

    pub(in crate::native_runner) fn note_mut(&mut self) -> Option<&mut u8> {
        match self {
            Self::Audio { note, .. } | Self::Midi { note, .. } => Some(note),
            Self::Drum(_) | Self::Sample(_) => None,
        }
    }

    /// The sample pad (Sampler sample slot or Drum kit voice) a tile plays; on Drum and Sampler
    /// slots a key is its pitch on that pad, so pads never cut each other.
    pub(in crate::native_runner) fn pad(&self) -> Option<u8> {
        match self {
            Self::Drum(hit) | Self::Sample(hit) => Some(hit.voice),
            Self::Audio { .. } | Self::Midi { .. } => None,
        }
    }

    pub(in crate::native_runner) fn same_voice(&self, other: &Self) -> bool {
        self.voice() == other.voice()
    }

    fn end_into(&self, out: &mut RoutedMusicalEvents) {
        match self {
            Self::Audio { channel, note, .. } => out.audio.push(MusicalEvent::NoteOff {
                channel: *channel,
                note: *note,
            }),
            Self::Midi { channel, note, .. } => out.midi.push(MusicalEvent::NoteOff {
                channel: *channel,
                note: *note,
            }),
            Self::Drum(hit) => out.tiles.push(TileHit {
                velocity: 0,
                ..hit.clone()
            }),
            Self::Sample(hit) => {
                out.tiles
                    .push(tile_release(hit.instrument_slot, hit.voice, hit.tile))
            }
        }
    }
}

/// A source's note-on for `slot`'s key `pitch`, with what it sounds as.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::native_runner) struct KeyPress {
    pub(in crate::native_runner) slot: u8,
    pub(in crate::native_runner) pitch: u8,
    pub(in crate::native_runner) sound: Sound,
    /// How long the note sounds on its own: a One-Shot instrument's Gate, an Arp turn's Gate or
    /// a MIDI Drum's Duration; None while it sounds until a release or plays its sample out.
    pub(in crate::native_runner) length_ms: Option<u32>,
    /// Down until a release: as its slot holds keys when the press lands, or always for a Notes
    /// In key on a MIDI Drum, held until its key-up.
    pub(in crate::native_runner) holds: bool,
    /// False for a One-Shot instrument set to ignore note-offs: its release ends the key but
    /// leaves the sound to play out.
    pub(in crate::native_runner) cuts: bool,
    /// The tile it was pressed from, for each Arp turn to play it at the X/Y lanes as they are
    /// then; None for a key from no tile.
    pub(in crate::native_runner) lane_source: Option<super::modulation::sampler::LaneSource>,
    /// The tile its On came from, or on a scan the lane, whose Off drops it while it waits for
    /// its Delay or Retrig; None for Notes In and events with no tile.
    pub(in crate::native_runner) origin: Option<u8>,
    /// The velocity of the Notes In key that pressed it, if one did: a closing Trigger Gate
    /// leaves it down, and each Arp turn strikes it again from this velocity.
    pub(in crate::native_runner) keyboard: Option<u8>,
    /// While its layer's Arp is on, its place among its event's Retrig hits: each earlier hit
    /// keeps the key in its Arp pool for the Arp Gate of the gap, the last until its Off. None
    /// for a press with no Retrig copies.
    pub(in crate::native_runner) arp_gap: Option<super::link_arp_pool::ArpGap>,
    /// The layer whose Link routed it, for tests that trace a held key back to its tile.
    #[cfg(test)]
    pub(in crate::native_runner) layer: Option<usize>,
    /// Whether it was pressed live, by a finger or a step's live tile, for tests that hold such a
    /// key to its finger-up whatever the Off row plays.
    #[cfg(test)]
    pub(in crate::native_runner) live: bool,
}

impl KeyPress {
    pub(in crate::native_runner) fn sound_into(&self, out: &mut RoutedMusicalEvents) {
        match &self.sound {
            Sound::Audio {
                channel,
                note,
                velocity,
            } => out.audio.push(self.note_on(*channel, *note, *velocity)),
            Sound::Midi {
                channel,
                note,
                velocity,
            } => out.midi.push(self.note_on(*channel, *note, *velocity)),
            Sound::Drum(hit) | Sound::Sample(hit) => out.tiles.push(hit.clone()),
        }
    }

    fn note_on(&self, channel: u8, note: u8, velocity: u8) -> MusicalEvent {
        MusicalEvent::NoteOn {
            channel,
            note,
            velocity,
            duration_ms: self.length_ms,
        }
    }
}

impl KeyEvent {
    /// The release of `slot`'s key `pitch`, on `pad` or with no pad on every pad.
    pub(in crate::native_runner) fn release(slot: u8, pitch: u8, pad: Option<u8>) -> Self {
        Self::Release {
            slot,
            pitch,
            pad,
            tile: None,
        }
    }
}

/// What sources send the instrument keyboards, in the order they play.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::native_runner) enum KeyEvent {
    Press(KeyPress),
    /// Releases `slot`'s key `pitch`, on one sample pad or, with no pad, on every pad.
    Release {
        slot: u8,
        pitch: u8,
        pad: Option<u8>,
        /// The tile its Off came from, or on a scan the lane, as a press's origin.
        tile: Option<u8>,
    },
    /// Releases every key the slots in this bit mask hold, but with `spares_keyboard` the keys
    /// Notes In pressed, which a closing Trigger Gate leaves down.
    ReleaseAll {
        slots: u16,
        spares_keyboard: bool,
    },
    /// A CC on the internal (`midi` false) or MIDI lane, in order with the notes around it; a
    /// `lane` one is a tile's X/Y lane value, which rides with the press right after it.
    Control {
        midi: bool,
        lane: bool,
        event: MusicalEvent,
    },
    /// A Link Bend lane's tile bend for `slot`, a 14-bit share of its range: the runner sends it
    /// through the slot's bend, in order with the notes around it.
    LaneBend {
        slot: u8,
        share: u16,
    },
    /// Where one tick ends and the next begins at one time, as a round or phase of a pulse step
    /// changes: releases go before presses only within a tick.
    NextTick,
}

#[derive(Clone, Debug)]
struct HeldKey {
    pitch: u8,
    sound: Sound,
    cuts: bool,
    /// Down until a release, as pressed on a Hold instrument or by a Notes In key with no length
    /// of its own; a One-Shot key, an Arp note or a MIDI Drum hit only remembers what it sounds.
    holds: bool,
    /// When it was pressed, in presses counted so far.
    pressed: u64,
    /// Whether a Notes In key pressed it.
    keyboard: bool,
    #[cfg(test)]
    trace: tracing::KeyTrace,
}

/// Every instrument's held keys, in fixed tables.
#[derive(Clone, Debug)]
pub(in crate::native_runner) struct HeldKeys {
    keys: Vec<[Option<HeldKey>; KEYS_PER_INSTRUMENT]>,
    presses: u64,
    #[cfg(test)]
    pub(in crate::native_runner) trace: tracing::Trace,
}

impl Default for HeldKeys {
    fn default() -> Self {
        Self {
            keys: vec![std::array::from_fn(|_| None); INSTRUMENT_COUNT],
            presses: 0,
            #[cfg(test)]
            trace: Default::default(),
        }
    }
}

impl HeldKeys {
    /// Plays `events` into `out` in order, under each instrument's Note Mode. Lane bends go
    /// through the runner's slot bends (`sound_keys`), never here.
    pub(in crate::native_runner) fn play(
        &mut self,
        events: impl IntoIterator<Item = KeyEvent>,
        out: &mut RoutedMusicalEvents,
    ) {
        for event in events {
            debug_assert!(
                !matches!(event, KeyEvent::LaneBend { .. }),
                "a lane bend reached the held keys"
            );
            match event {
                KeyEvent::Press(press) => self.press(press, out),
                KeyEvent::Release {
                    slot, pitch, pad, ..
                } => self.release(slot, pitch, pad, out),
                KeyEvent::ReleaseAll {
                    slots,
                    spares_keyboard,
                } => self.release_where(slots, |key| !(spares_keyboard && key.keyboard), out),
                KeyEvent::Control { midi, event, .. } if midi => out.midi.push(event),
                KeyEvent::Control { event, .. } => out.audio.push(event),
                KeyEvent::LaneBend { .. } | KeyEvent::NextTick => {}
            }
        }
    }

    /// A press of a held key, or of a sound another key holds, strikes it again. A Hold
    /// instrument ends what the key sounded first, with every key sharing that sound; a One-Shot
    /// one sounds once more and keeps the key's other voices ringing. Keys that held the new sound
    /// share it.
    fn press(&mut self, press: KeyPress, out: &mut RoutedMusicalEvents) {
        let hold = press.holds;
        let slot = usize::from(press.slot);
        if slot >= self.keys.len() {
            press.sound_into(out);
            return;
        }
        let voice = press.sound.voice();
        let pad = press.sound.pad();
        let mut struck = false;
        for index in 0..KEYS_PER_INSTRUMENT {
            let Some(key) = self.keys[slot][index].take_if(|key| {
                key.pitch == press.pitch
                    && key.sound.pad() == pad
                    && (hold || key.sound.voice() == voice)
            }) else {
                continue;
            };
            // A strike leaves a sound that ends by itself to play on, but a held one (also as
            // pressed before a Note Mode change) ends first like any Hold strike.
            if !key.holds {
                continue;
            }
            if key.sound.voice() != voice {
                self.end_voice(&key.sound, key.cuts, out);
            } else if !struck {
                if key.cuts {
                    key.sound.end_into(out);
                }
                struck = true;
            }
        }
        if hold && !struck {
            if let Some(sounding) = self
                .keys
                .iter()
                .flatten()
                .flatten()
                .find(|key| key.sound.voice() == voice)
                .filter(|key| key.cuts)
            {
                sounding.sound.end_into(out);
            }
        }
        if self.keys[slot].iter().all(Option::is_some) {
            // A full table makes room with its oldest key that is not held down, which it only
            // forgets as its sound plays on; with every key down it lets go of the oldest one.
            let oldest = (0..KEYS_PER_INSTRUMENT)
                .min_by_key(|index| {
                    self.keys[slot][*index]
                        .as_ref()
                        .map_or((false, 0), |key| (key.holds, key.pressed))
                })
                .and_then(|index| self.keys[slot][index].take());
            if let Some(oldest) = oldest.filter(|oldest| oldest.holds) {
                self.end_voice(&oldest.sound, oldest.cuts, out);
            }
        }
        self.presses = self.presses.wrapping_add(1);
        #[cfg(test)]
        let trace = self.trace_strike(&press);
        press.sound_into(out);
        // A key held down always ends at its release.
        let holds = hold && press.length_ms.is_none();
        let key = HeldKey {
            pitch: press.pitch,
            sound: press.sound,
            cuts: press.cuts || holds,
            holds,
            pressed: self.presses,
            keyboard: press.keyboard.is_some(),
            #[cfg(test)]
            trace,
        };
        if let Some(free) = self.keys[slot].iter_mut().find(|entry| entry.is_none()) {
            *free = Some(key);
        }
    }

    fn release(&mut self, slot: u8, pitch: u8, pad: Option<u8>, out: &mut RoutedMusicalEvents) {
        let slot = usize::from(slot);
        if slot >= self.keys.len() {
            return;
        }
        // A One-Shot key whose note-offs are ignored stays, so a drain can still end its sound.
        for index in 0..KEYS_PER_INSTRUMENT {
            if let Some(key) = self.keys[slot][index].take_if(|key| {
                key.pitch == pitch
                    && pad.is_none_or(|pad| key.sound.pad() == Some(pad))
                    && (key.holds || key.cuts)
            }) {
                self.end_key(&key, key.cuts, out);
            }
        }
    }

    /// Ends what `key` sounds, as `end_voice` does, except that a key only remembered leaves a
    /// voice another key still holds down alone, such as a Hold slot's note on a MIDI channel
    /// that a One-Shot MIDI Inst. shares.
    fn end_key(&mut self, key: &HeldKey, cuts: bool, out: &mut RoutedMusicalEvents) {
        let voice = key.sound.voice();
        let held_elsewhere = || {
            self.keys
                .iter()
                .flatten()
                .flatten()
                .any(|other| other.holds && other.sound.voice() == voice)
        };
        if key.holds || !held_elsewhere() {
            self.end_voice(&key.sound, cuts, out);
        }
    }

    /// Ends `sound`, unless its note-offs are ignored, and lets go of every other key that
    /// shares its voice.
    fn end_voice(&mut self, sound: &Sound, cuts: bool, out: &mut RoutedMusicalEvents) {
        let voice = sound.voice();
        if cuts {
            sound.end_into(out);
        }
        // Internal and tile voices belong to one slot; a MIDI channel may serve several.
        let slot = match voice {
            Voice::Audio(slot, _) | Voice::Tile(slot, _, _) => Some(usize::from(slot)),
            Voice::Midi(..) => None,
        };
        let tables = self.keys.iter_mut().enumerate();
        for (_, table) in tables.filter(|(index, _)| slot.is_none_or(|slot| slot == *index)) {
            for entry in table.iter_mut() {
                entry.take_if(|key| key.sound.voice() == voice);
            }
        }
    }

    /// Releases every key held by a slot in the `slots` bit mask, or only those `matches` keeps,
    /// and ends its sound even where the instrument ignores note-offs: a drain always goes quiet.
    fn release_where(
        &mut self,
        slots: u16,
        matches: impl Fn(&HeldKey) -> bool,
        out: &mut RoutedMusicalEvents,
    ) {
        for slot in (0..self.keys.len()).filter(|slot| slots & (1 << slot) != 0) {
            for index in 0..KEYS_PER_INSTRUMENT {
                if let Some(key) = self.keys[slot][index].take_if(|key| matches(key)) {
                    self.end_key(&key, true, out);
                }
            }
        }
    }

    /// Releases every key the slots in the `slots` bit mask hold.
    pub(in crate::native_runner) fn release_slots(
        &mut self,
        slots: u16,
        out: &mut RoutedMusicalEvents,
    ) {
        self.release_where(slots, |_| true, out);
    }

    /// Releases every held key into `out`.
    pub(in crate::native_runner) fn release_all(&mut self, out: &mut RoutedMusicalEvents) {
        self.release_slots(u16::MAX, out);
    }

    /// Releases every held key but those `keeps` names by slot, pitch and pad.
    /// Each release ends its sound as a note-off does: a One-Shot that ignores note-offs plays
    /// out. A released key on the voice of a kept key held down is only forgotten, so that key
    /// sounds on until its own release; so is a released key whose sound ends by itself on any
    /// kept key's voice. A released Hold key under a kept One-Shot still ends.
    pub(in crate::native_runner) fn release_all_but(
        &mut self,
        keeps: impl Fn(u8, u8, Option<u8>) -> bool,
        out: &mut RoutedMusicalEvents,
    ) {
        let kept = |slot: usize, key: &HeldKey| keeps(slot as u8, key.pitch, key.sound.pad());
        let kept_voices = (self.keys.iter().enumerate())
            .flat_map(|(slot, table)| {
                let keys = table.iter().flatten();
                keys.filter(move |key| kept(slot, key))
                    .map(|key| (key.sound.voice(), key.holds))
            })
            .collect::<Vec<_>>();
        for slot in 0..self.keys.len() {
            for index in 0..KEYS_PER_INSTRUMENT {
                let Some(key) = self.keys[slot][index].take_if(|key| !kept(slot, key)) else {
                    continue;
                };
                let voice = key.sound.voice();
                let kept_holds_voice = kept_voices.contains(&(voice, true));
                let kept_plays_voice = kept_voices.contains(&(voice, false));
                if !(kept_holds_voice || kept_plays_voice && !key.holds) {
                    self.end_key(&key, key.cuts, out);
                }
            }
        }
    }

    /// Releases the keys `slot` holds on sample pad `pad`.
    pub(in crate::native_runner) fn release_pad(
        &mut self,
        slot: u8,
        pad: u8,
        out: &mut RoutedMusicalEvents,
    ) {
        let slots = 1_u16.checked_shl(u32::from(slot)).unwrap_or(0);
        self.release_where(slots, |key| key.sound.pad() == Some(pad), out);
    }

    /// Releases the keys of `slot` that sound on MIDI out.
    pub(in crate::native_runner) fn release_midi_keys(
        &mut self,
        slot: u8,
        out: &mut RoutedMusicalEvents,
    ) {
        let slots = 1_u16.checked_shl(u32::from(slot)).unwrap_or(0);
        self.release_where(slots, |key| matches!(key.sound, Sound::Midi { .. }), out);
    }
}

#[cfg(test)]
mod tracing;
#[cfg(test)]
pub(in crate::native_runner) use tracing::{tag_layer, tag_live};
#[cfg(test)]
mod tests;
