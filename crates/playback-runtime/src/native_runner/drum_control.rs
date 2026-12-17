use super::grid_assign::GridAssign;
use super::NativeRunner;
use crate::native_runner::InstrumentType;
use crate::protocol::TileHit;

impl NativeRunner {
    pub(super) fn enter_drum_assign(&mut self, slot: usize, voice: usize) {
        if self
            .instruments
            .get(slot)
            .is_none_or(|instrument| instrument.kind != InstrumentType::Drum)
            || voice >= 8
        {
            return;
        }
        if self.drum_selected_voices[slot] != voice {
            self.drum_selected_voices[slot] = voice;
            self.show_instrument_rows_keeping_cursor(slot);
            self.rebase_and_recompose_modulation_key(&format!("instruments.{slot}.drum.voice"));
        }
        self.grid_assign = Some(GridAssign::Drum { slot });
        self.show_toast(format!("V{}: press tiles to assign", voice + 1));
    }

    /// Selects Sample Slot `sample_slot` of sampler `slot` as its row does, for an Assign that
    /// stamps it.
    pub(super) fn select_sample_slot(&mut self, slot: usize, sample_slot: usize) {
        let Some(instrument) = self
            .instruments
            .get_mut(slot)
            .filter(|instrument| instrument.kind == InstrumentType::Sampler)
        else {
            return;
        };
        let sample_slot = sample_slot.min(7);
        if instrument.selected_sample_slot == sample_slot {
            return;
        }
        instrument.selected_sample_slot = sample_slot;
        self.show_sampler_rows_for_slot(slot);
        self.rebase_and_recompose_modulation_key(&format!(
            "instruments.{slot}.sample.selectedSlot"
        ));
        self.mark_fast_autosave_dirty();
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
        self.pending.tile_hits.push(TileHit {
            instrument_slot: slot as u8,
            voice: voice as u8,
            tile: 0,
            pitch_cents: 0,
            velocity: 100,
            midi_note: super::drum_config::drum_voice_midi_note(
                &self.instruments[slot].drum_config,
                voice as u8,
            ),
        });
    }
}
