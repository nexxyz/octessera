//! Gate: how long a One-Shot Synth, FM, Plucked or MIDI Inst. note holds before it releases, as
//! if its key were held that long; a note-off ends it sooner when the instrument's Note Off cuts.

use super::held_keys::KeyEvent;
use super::modulation::sampler::{holds_keys, note_off_cuts};
use super::{InstrumentDto, InstrumentType, NativeInstrumentSlot, NativeRunner};
use crate::delay_timing::clamp_visible_bpm;
use crate::native_menu::{NativeMenuNoteGate, NOTE_GATE_MS};
use crate::timing_units::{note_unit_to_pulses, NOTE_UNIT_OPTIONS};
use platform_core::NoteBehavior;

impl NativeMenuNoteGate {
    pub(super) fn apply(&mut self, slot: &InstrumentDto) {
        if let Some(mode) = slot.gate_mode.as_deref() {
            self.by_note = mode == "note";
        }
        if let Some(ms) = slot.gate_ms {
            self.ms = ms.clamp(NOTE_GATE_MS.0, NOTE_GATE_MS.1);
        }
        if let Some(note) = slot.gate_note.as_deref().and_then(note_unit) {
            self.note = note;
        }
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
    /// MIDI Drum, which has its own Duration.
    pub(super) fn gate_length_ms(&self, bpm: f64) -> Option<u32> {
        let plays_tiles = matches!(
            self.kind,
            InstrumentType::Drum | InstrumentType::Sampler | InstrumentType::MidiDrum
        );
        if plays_tiles || self.note_behavior == NoteBehavior::Hold {
            return None;
        }
        if !self.gate.by_note {
            return Some(u32::from(self.gate.ms));
        }
        let pulses = f64::from(note_unit_to_pulses(self.gate.note));
        Some((pulses * 2500.0 / clamp_visible_bpm(bpm)).round().max(1.0) as u32)
    }
}

/// Plays each press as its slot is when the press lands, however the slot was when the press was
/// routed: held down on a Hold slot, ended by an Off as the slot's Note Off says, and held for the
/// slot's Gate at `bpm` unless it is held down anyway or has a length of its own, an Arp turn's;
/// a MIDI Drum hit that is not held plays the slot's Duration.
pub(super) fn land_presses(keys: &mut [KeyEvent], instruments: &[NativeInstrumentSlot], bpm: f64) {
    for event in keys {
        let KeyEvent::Press(press) = event else {
            continue;
        };
        let Some(instrument) = instruments.get(usize::from(press.slot)) else {
            continue;
        };
        press.holds |= holds_keys(instrument);
        press.cuts = note_off_cuts(instrument);
        if instrument.kind == InstrumentType::MidiDrum && !press.holds {
            let duration_ms = u32::from(instrument.midi_drum.settings.gate_ms);
            press.length_ms = Some(duration_ms).filter(|duration_ms| *duration_ms > 0);
        } else if press.length_ms.is_none() && !press.holds {
            press.length_ms = instrument.gate_length_ms(bpm);
        }
    }
}

impl NativeRunner {
    /// Applies an edit of `slot`'s Gate Mode, Gate or Gate Note row.
    pub(super) fn fast_note_gate_key(&mut self, slot: usize, key: &str, field: &str) -> bool {
        let number = self.menu.number_for_key(key);
        let value = self.menu.value_for_key(key);
        let Some(gate) = self
            .instruments
            .get_mut(slot)
            .map(|instrument| &mut instrument.gate)
        else {
            return false;
        };
        let before = *gate;
        match field {
            "gateMode" => gate.by_note = value.as_deref() == Some("note"),
            "gateMs" => {
                if let Some(ms) = number.and_then(|ms| u16::try_from(ms).ok()) {
                    gate.ms = ms.clamp(NOTE_GATE_MS.0, NOTE_GATE_MS.1);
                }
            }
            "gateNote" => {
                if let Some(note) = value.as_deref().and_then(note_unit) {
                    gate.note = note;
                }
            }
            _ => return false,
        }
        if *gate != before {
            if field == "gateMode" {
                self.show_instrument_rows_keeping_cursor(slot);
            }
            self.rebase_and_recompose_modulation_key(key);
            self.mark_fast_autosave_dirty();
        }
        true
    }
}
