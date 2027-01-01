//! The keys each instrument holds, the one record of what sounds. A source's note-on presses a
//! key, the pitch it played before Play Transpose, and its note-off releases it, from any source;
//! each held key keeps the voice it sounds, so its release ends exactly that voice. A press of a
//! held key strikes it again, and a key nothing releases keeps sounding. A One-Shot key sounds
//! once and stays in the table only so that a note-off or a drain can still end its sound; an
//! ignored note-off leaves it there, until a drain, a new strike or a full table forgets it.

use super::modulation::RoutedMusicalEvents;
use platform_core::INSTRUMENT_COUNT;

mod key_events;
use super::player::{ArpTurn, Player};
use key_events::Voice;
pub(in crate::native_runner) use key_events::{KeyEvent, KeyPress, KeyRelease, Landed, Sound};

const KEYS_PER_INSTRUMENT: usize = 64;

#[derive(Clone, Debug)]
struct HeldKey {
    note: u8,
    /// Whose turn it is, for an Arp's note.
    turn: Option<ArpTurn>,
    sound: Sound,
    cuts: bool,
    /// Down until a release, as pressed on a Hold instrument or by a Notes In key with no length
    /// of its own; a One-Shot key, an Arp note or a MIDI Drum hit only remembers what it sounds.
    holds: bool,
    /// An Arp turn that ends by its Gate, whatever its key's release does.
    gated: bool,
    /// When it was pressed, in presses counted so far.
    pressed: u64,
    player: Player,
    #[cfg(test)]
    trace: tracing::KeyTrace,
}

/// Every instrument's held keys, in fixed tables.
#[derive(Clone, Debug)]
pub(in crate::native_runner) struct HeldKeys {
    keys: Vec<[Option<HeldKey>; KEYS_PER_INSTRUMENT]>,
    presses: u64,
    /// Each slot's pads assigned another sound since a live press last struck them, a bit per pad:
    /// the live press before that has nothing left to let go.
    reassigned: [u64; INSTRUMENT_COUNT],
    #[cfg(test)]
    pub(in crate::native_runner) trace: tracing::Trace,
}

impl Default for HeldKeys {
    fn default() -> Self {
        Self {
            keys: vec![std::array::from_fn(|_| None); INSTRUMENT_COUNT],
            presses: 0,
            reassigned: [0; INSTRUMENT_COUNT],
            #[cfg(test)]
            trace: Default::default(),
        }
    }
}

impl HeldKeys {
    /// Plays `events`, what `land_keys` made of them, into `out` in order, each press as `land` has
    /// it land. Controls go out from `play_keys`, never here. `lets_up` tells whether a release lets
    /// up the key of a slot, note and pad voice.
    pub(in crate::native_runner) fn play(
        &mut self,
        events: impl IntoIterator<Item = KeyEvent>,
        land: impl Fn(&KeyPress) -> Landed,
        lets_up: impl Fn(&KeyRelease, (u8, u8, Option<u8>)) -> bool,
        out: &mut RoutedMusicalEvents,
    ) {
        for event in events {
            match event {
                KeyEvent::Press(press, Some(sound)) => {
                    let landed = land(&press);
                    self.press(press, sound, landed, out);
                }
                KeyEvent::Release(release, _) if self.has_forgotten(&release) => {}
                KeyEvent::Release(release, voice) => {
                    let names = |key: &HeldKey| {
                        key.note == release.note
                            && voice.is_none_or(|voice| key.sound.pad_voice() == Some(voice))
                    };
                    self.release(release.slot, names, out);
                }
                KeyEvent::ReleaseTurns { slot, note, turn } => {
                    self.release_turns(slot, note, turn, out);
                }
                KeyEvent::ReleaseAll { slots, drain, .. } if drain.leaves_nothing() => {
                    self.release_slots(slots, out);
                }
                KeyEvent::ReleaseAll { slots, drain, kept } => {
                    let keeps = |slot: u8, key: &HeldKey| {
                        slots >> slot & 1 == 0
                            || drain.leaves(key.player)
                            || kept.iter().any(|release| {
                                lets_up(release, (slot, key.note, key.sound.pad_voice()))
                            })
                    };
                    self.release_unless(keeps, drain.cuts_all(), out);
                }
                KeyEvent::Press(_, None) | KeyEvent::Control(_) => {
                    debug_assert!(false, "the held keys got {event:?}");
                }
                KeyEvent::NextTick => {}
            }
        }
    }

    /// A press of a held key, or of a sound another key holds, strikes it again. A Hold
    /// instrument ends what the key sounded first, with every key sharing that sound; a One-Shot
    /// one sounds once more and keeps the key's other voices ringing. Keys that held the new sound
    /// share it.
    fn press(
        &mut self,
        press: KeyPress,
        sound: Sound,
        landed: Landed,
        out: &mut RoutedMusicalEvents,
    ) {
        let hold = landed.holds;
        let slot = usize::from(press.slot);
        if slot >= self.keys.len() {
            sound.start_into(landed.length_ms, out);
            return;
        }
        if press.is_live() {
            self.reassigned[slot] &= !(1 << press.pad.index());
        }
        let voice = sound.voice();
        let pad_voice = sound.pad_voice();
        let mut struck = false;
        for index in 0..KEYS_PER_INSTRUMENT {
            let Some(key) = self.keys[slot][index].take_if(|key| {
                key.note == press.note
                    && key.sound.pad_voice() == pad_voice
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
        let trace = self.trace_strike(&press, &sound);
        sound.start_into(landed.length_ms, out);
        // A key held down always ends at its release.
        let holds = hold && landed.length_ms.is_none();
        let key = HeldKey {
            note: press.note,
            sound,
            cuts: landed.cuts || holds,
            holds,
            gated: landed.gated,
            pressed: self.presses,
            player: press.player,
            turn: press.turn,
            #[cfg(test)]
            trace,
        };
        if let Some(free) = self.keys[slot].iter_mut().find(|entry| entry.is_none()) {
            *free = Some(key);
        }
    }

    fn release(
        &mut self,
        slot: u8,
        names: impl Fn(&HeldKey) -> bool,
        out: &mut RoutedMusicalEvents,
    ) {
        let slot = usize::from(slot);
        if slot >= self.keys.len() {
            return;
        }
        // A One-Shot key whose note-offs are ignored stays, so a drain can still end its sound.
        for index in 0..KEYS_PER_INSTRUMENT {
            if let Some(key) =
                self.keys[slot][index].take_if(|key| names(key) && (key.holds || key.cuts))
            {
                self.end_key(&key, key.cuts, out);
            }
        }
    }

    /// Ends what `turn` still sounds of its key `note`, each voice another key struck since only
    /// forgotten.
    fn release_turns(&mut self, slot: u8, note: u8, turn: ArpTurn, out: &mut RoutedMusicalEvents) {
        let slot = usize::from(slot);
        if slot >= self.keys.len() {
            return;
        }
        for index in 0..KEYS_PER_INSTRUMENT {
            let Some(key) = self.keys[slot][index].take_if(|key| {
                (key.turn, key.note) == (Some(turn), note) && !key.gated && key.cuts
            }) else {
                continue;
            };
            let voice = key.sound.voice();
            let struck_since = (self.keys.iter().flatten().flatten())
                .any(|other| other.pressed > key.pressed && other.sound.voice() == voice);
            if !struck_since {
                self.end_key(&key, true, out);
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
        // Internal and pad voices belong to one slot; a MIDI channel may serve several.
        let slot = match voice {
            Voice::Audio(slot, _) | Voice::Pad(slot, _, _) => Some(usize::from(slot)),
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

    /// Whether `layer` plays one of the keys.
    pub(in crate::native_runner) fn plays_for(&self, layer: usize) -> bool {
        let mut keys = self.keys.iter().flatten().flatten();
        keys.any(|key| key.player.layer() == Some(layer))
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

    /// Releases every held key but those `keeps` names by slot, note and pad voice, as
    /// `release_unless` does, a One-Shot that ignores note-offs playing out.
    pub(in crate::native_runner) fn release_all_but(
        &mut self,
        keeps: impl Fn(u8, u8, Option<u8>) -> bool,
        out: &mut RoutedMusicalEvents,
    ) {
        let keeps = |slot: u8, key: &HeldKey| keeps(slot, key.note, key.sound.pad_voice());
        self.release_unless(keeps, false, out);
    }

    /// Releases every held key but those `keeps` picks by slot. Each release ends its sound as a
    /// note-off does, with `cuts_all` also where the instrument ignores note-offs. A released key
    /// on the voice of a kept key held down is only forgotten, so that key sounds on until its own
    /// release; so is a released key whose sound ends by itself on any kept key's voice. A released
    /// Hold key under a kept One-Shot still ends.
    fn release_unless(
        &mut self,
        keeps: impl Fn(u8, &HeldKey) -> bool,
        cuts_all: bool,
        out: &mut RoutedMusicalEvents,
    ) {
        let kept = |slot: usize, key: &HeldKey| keeps(slot as u8, key);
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
                    self.end_key(&key, cuts_all || key.cuts, out);
                }
            }
        }
    }

    /// Forgets the live presses of `slot`'s `pads`, a bit per pad, as each got another sound.
    pub(in crate::native_runner) fn forget_live_presses(&mut self, slot: u8, pads: u64) {
        if let Some(reassigned) = self.reassigned.get_mut(usize::from(slot)) {
            *reassigned |= pads;
        }
    }

    /// Whether the press `release` lets go of was forgotten.
    pub(in crate::native_runner) fn has_forgotten(&self, release: &KeyRelease) -> bool {
        let pads = self.reassigned.get(usize::from(release.slot));
        release.live && pads.is_some_and(|pads| pads >> release.pad.index() & 1 == 1)
    }

    /// Releases the keys `slot` holds on its Sampler sample slot or Drum kit voice `pad_voice`.
    pub(in crate::native_runner) fn release_pad_voice(
        &mut self,
        slot: u8,
        pad_voice: u8,
        out: &mut RoutedMusicalEvents,
    ) {
        let slots = 1_u16.checked_shl(u32::from(slot)).unwrap_or(0);
        self.release_where(slots, |key| key.sound.pad_voice() == Some(pad_voice), out);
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
mod tests;
#[cfg(test)]
mod tracing;
