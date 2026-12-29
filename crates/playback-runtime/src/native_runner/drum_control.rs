use super::grid_assign::GridAssign;
use super::menu_catch_up::{InstrumentRows, StaleRows};
use super::NativeRunner;
use crate::native_runner::InstrumentType;
use crate::protocol::{PadEvent, PadHit};

impl NativeRunner {
    /// Selects voice `voice` of Drum kit `slot` as its Voice row does, the rows following;
    /// whether it changed.
    pub(super) fn select_drum_voice(&mut self, slot: usize, voice: usize) -> bool {
        let is_drum = self
            .instruments
            .get(slot)
            .is_some_and(|instrument| instrument.kind == InstrumentType::Drum);
        if !is_drum || voice >= 8 || self.drum_selected_voices[slot] == voice {
            return false;
        }
        self.drum_selected_voices[slot] = voice;
        self.show_rows(StaleRows::Instrument(slot, InstrumentRows::All));
        true
    }

    pub(super) fn enter_drum_assign(&mut self, slot: usize, voice: usize) {
        if self
            .instruments
            .get(slot)
            .is_none_or(|instrument| instrument.kind != InstrumentType::Drum)
            || voice >= 8
        {
            return;
        }
        if self.select_drum_voice(slot, voice) {
            self.rebase_and_recompose_modulation_key(&format!("instruments.{slot}.drum.voice"));
        }
        self.grid_assign = Some(GridAssign::Drum { slot });
        self.show_toast(format!("V{}: press tiles to assign", voice + 1));
    }

    pub(super) fn preview_drum_voice(&mut self, slot: usize, voice: usize) {
        if voice >= 8
            || self
                .instruments
                .get(slot)
                .is_none_or(|instrument| instrument.kind != InstrumentType::Drum)
        {
            return;
        }
        self.pending.pad_events.push(PadEvent::Hit(PadHit {
            instrument_slot: slot as u8,
            voice: voice as u8,
            pad: 0,
            pitch_cents: 0,
            velocity: self.instruments[slot].velocity_shape.apply(100),
            length_ms: None,
            midi_note: super::drum_config::drum_voice_midi_note(
                &self.instruments[slot].drum_config,
                voice as u8,
            ),
        }));
    }
}
