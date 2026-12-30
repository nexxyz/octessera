//! Gate: how long a One-Shot Synth, FM, Plucked or MIDI Inst. note, or a MIDI Drum hit, holds
//! before it releases, as if its key were held that long; a note-off ends it sooner when the
//! instrument's Note Off cuts. Off gives the note no release of its own.

use super::held_keys::{KeyPress, Landed};
use super::pad::Pad;
use super::{InstrumentType, NativeInstrumentSlot, NativeRunner};
use crate::delay_timing::clamp_visible_bpm;
use crate::native_menu::{NativeMenuNoteGate, NOTE_GATE_MS};
use crate::timing_units::{note_unit_to_pulses, NOTE_UNIT_OPTIONS};
use platform_core::NoteBehavior;

impl NativeMenuNoteGate {
    /// Takes a saved Gate Mode, Gate and Gate Note, each when present.
    pub(super) fn apply(&mut self, mode: Option<&str>, ms: Option<u16>, note: Option<&str>) {
        if let Some(mode) = mode {
            self.by_note = mode == "note";
        }
        if let Some(ms) = ms {
            self.ms = gate_across_off(ms.into(), self.ms);
        }
        if let Some(note) = note.and_then(note_unit) {
            self.note = note;
        }
    }

    /// The saved Gate Mode.
    pub(super) fn mode_wire(&self) -> &'static str {
        if self.by_note {
            "note"
        } else {
            "ms"
        }
    }

    /// How long a note of a `kind` slot holds at `bpm`: the Gate in ms mode, `None` when it is
    /// Off on a type whose notes end on their own (elsewhere Off plays the shortest Gate), or
    /// the Gate Note at the tempo when the note starts.
    pub(super) fn length_ms(&self, bpm: f64, kind: InstrumentType) -> Option<u32> {
        if !self.by_note {
            if self.ms == 0 && !kind.notes_end_on_their_own() {
                return Some(u32::from(NOTE_GATE_MS.0));
            }
            return Some(u32::from(self.ms)).filter(|ms| *ms > 0);
        }
        let pulses = f64::from(note_unit_to_pulses(self.note));
        Some((pulses * 2500.0 / clamp_visible_bpm(bpm)).round().max(1.0) as u32)
    }
}

/// Gate `value` as it may be: 0 (Off) or 10 to 2000 ms. A value in the gap, as a 1 ms turn
/// past either end reaches, lands on the gap's far side from `before`.
pub(super) fn gate_across_off(value: i32, before: u16) -> u16 {
    let (min, max) = NOTE_GATE_MS;
    match value {
        ..=0 => 0,
        value if value < i32::from(min) && before == 0 => min,
        value if value < i32::from(min) => 0,
        value => value.min(i32::from(max)) as u16,
    }
}

fn note_unit(note: &str) -> Option<&'static str> {
    NOTE_UNIT_OPTIONS
        .iter()
        .find(|option| **option == note)
        .copied()
}

impl NativeInstrumentSlot {
    /// How long this instrument's Link notes hold at `bpm`: its Gate on a One-Shot pitched
    /// instrument; None on a Hold one, on a Drum or Sampler, which plays its sample out, and on a
    /// MIDI Drum, which has its own Gate.
    pub(super) fn gate_length_ms(&self, bpm: f64) -> Option<u32> {
        if self.kind.plays_pads() || self.note_behavior == NoteBehavior::Hold {
            return None;
        }
        self.gate.length_ms(bpm, self.kind)
    }
}

/// How `press` plays on its slot as the slot is when the press lands, however the slot was when the
/// press was routed: held down on a Hold slot, ended by an Off as the slot's Note Off says, and held
/// for the slot's Gate at `bpm` unless it is held down anyway or has a length of its own, an Arp
/// turn's. A pad plays its sound out whatever length it is given, but on a Hold Sampler, and a MIDI
/// Drum hit that is not held plays the slot's MIDI Drum Gate at `bpm`.
pub(super) fn land_press(
    press: &KeyPress,
    instruments: &[NativeInstrumentSlot],
    bpm: f64,
) -> Landed {
    let Some(instrument) = instruments.get(usize::from(press.slot)) else {
        return Landed {
            length_ms: press.length_ms,
            holds: press.holds,
            cuts: true,
            gated: press.length_ms.is_some(),
        };
    };
    let holds = press.holds || holds_keys(instrument);
    let gated = press.length_ms.is_some() && gates_turns(instrument, press.pad);
    let length_ms = match instrument.kind {
        InstrumentType::Drum | InstrumentType::Sampler => press.length_ms.filter(|_| gated),
        InstrumentType::MidiDrum if !holds => {
            let gate = &instrument.midi_drum.settings.gate;
            gate.length_ms(bpm, instrument.kind)
        }
        _ if holds => press.length_ms,
        _ => press.length_ms.or_else(|| instrument.gate_length_ms(bpm)),
    };
    Landed {
        length_ms,
        holds,
        cuts: note_off_cuts(instrument),
        gated,
    }
}

/// Whether an Arp turn of a key on `pad` ends by the turn's Gate on `instrument`, not by its key's
/// release: a pitched note, or a pad of a Hold Sampler.
fn gates_turns(instrument: &NativeInstrumentSlot, pad: Option<Pad>) -> bool {
    match instrument.kind {
        InstrumentType::Sampler => holds_keys(instrument) && pad.is_some(),
        kind => !kind.plays_pads(),
    }
}

/// Whether a note-off ends what `instrument` sounds: always in Hold, and on a One-Shot instrument
/// (every Drum and MIDI Drum is one) only with its Note Off at `cut`.
fn note_off_cuts(instrument: &NativeInstrumentSlot) -> bool {
    holds_keys(instrument) || instrument.note_off_cuts
}

/// Whether `instrument` holds a pressed key down until its release: in Hold, which no Drum or
/// MIDI Drum is.
pub(super) fn holds_keys(instrument: &NativeInstrumentSlot) -> bool {
    !instrument.kind.strikes() && instrument.note_behavior == NoteBehavior::Hold
}

impl NativeRunner {
    /// Applies an edit of `slot`'s Gate Mode, Gate or Gate Note row, or of its MIDI Drum's.
    pub(super) fn fast_note_gate_key(&mut self, slot: usize, key: &str, field: &str) -> bool {
        let number = self.menu.number_for_key(key);
        let value = self.menu.value_for_key(key);
        let (field, midi_drum) = match field.strip_prefix("midiDrum.") {
            Some(field) => (field, true),
            None => (field, false),
        };
        let Some(gate) = self.instruments.get_mut(slot).map(|instrument| {
            if midi_drum {
                &mut instrument.midi_drum.settings.gate
            } else {
                &mut instrument.gate
            }
        }) else {
            return false;
        };
        let before = *gate;
        match field {
            "gateMode" => gate.by_note = value.as_deref() == Some("note"),
            "gateMs" => {
                if let Some(ms) = number {
                    gate.ms = gate_across_off(ms, gate.ms);
                }
            }
            "gateNote" => {
                if let Some(note) = value.as_deref().and_then(note_unit) {
                    gate.note = note;
                }
            }
            _ => return false,
        }
        let after = *gate;
        if field == "gateMs" && number.is_some_and(|value| value != i32::from(after.ms)) {
            self.menu.set_number_value_for_key(key, i32::from(after.ms));
        }
        if after != before {
            if field == "gateMode" {
                self.show_instruments_rows(&[slot]);
            }
            self.rebase_and_recompose_modulation_key(key);
            self.mark_fast_autosave_dirty();
        }
        true
    }
}
