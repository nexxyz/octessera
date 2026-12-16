//! What a typed slot's type switch and its Defaults row do beyond the slot itself: bindings to
//! the type the slot left stay saved but do nothing, and a toast counts them.

use super::{InstrumentType, NativeRunner};
use crate::native_menu::TypedSlot;

impl NativeRunner {
    /// Every saved binding whose key sits under `prefix`: Aux and Shift-Aux turns, CC In, Link
    /// LFOs, Play XY, layer X/Y slots, Faders sliders and Faders tiles.
    pub(super) fn bindings_under(&self, prefix: &str) -> usize {
        let param_keys = self
            .layers
            .iter()
            .flat_map(|layer| layer.param_mods.x.iter().chain(&layer.param_mods.y))
            .chain([&self.xy.x_binding, &self.xy.y_binding])
            .chain(self.midi_cc_mappings.iter().map(|mapping| &mapping.target))
            .chain(self.link_lfos.iter().map(|lfo| &lfo.target))
            .chain(self.faders.sliders.iter().flatten())
            .filter_map(|binding| binding.as_ref().map(|binding| binding.key.as_str()));
        let turn_keys = self
            .aux_bindings
            .iter()
            .chain(&self.shift_aux_bindings)
            .filter_map(|binding| binding.as_ref()?.turn_key.as_deref());
        let tile_keys = self
            .faders
            .tiles
            .iter()
            .filter_map(|tile| tile.mapping.target.as_deref());
        param_keys
            .chain(turn_keys)
            .chain(tile_keys)
            .filter(|key| key.starts_with(prefix))
            .count()
    }

    /// The bindings instrument `index` leaves inactive when it turns into `kind`: those to its
    /// current type's block.
    pub(super) fn instrument_switch_inactive(&self, index: usize, kind: InstrumentType) -> usize {
        self.instruments
            .get(index)
            .filter(|instrument| instrument.kind != kind)
            .and_then(|instrument| instrument.kind.type_block())
            .map_or(0, |block| {
                self.bindings_under(&format!("instruments.{index}.{block}."))
            })
    }

    /// Shows `head`, and after it how many bindings a type switch left inactive, when any did.
    pub(super) fn show_type_switch_toast(&mut self, head: Option<String>, inactive: usize) {
        let note = match inactive {
            0 => None,
            1 => Some("1 binding not active".to_string()),
            count => Some(format!("{count} bindings not active")),
        };
        match (head, note) {
            (Some(head), Some(note)) => self.show_toast(format!("{head}. {note}")),
            (Some(message), None) | (None, Some(message)) => self.show_toast(message),
            (None, None) => {}
        }
    }

    /// The Defaults row: the slot's active type takes its defaults back; bindings and the other
    /// types' remembered values stay.
    pub(super) fn reset_type_to_defaults(&mut self, slot: TypedSlot) {
        let label = match slot {
            TypedSlot::Instrument(index) => self.reset_instrument_type_to_defaults(index),
        };
        if let Some(label) = label {
            self.show_toast(format!("Defaults: {label}"));
        }
    }

    /// What a Defaults confirmation names: the slot, its active type's label, and the content
    /// that stays (with its leading space; empty when the type has none).
    pub(super) fn typed_slot_names(
        &self,
        slot: TypedSlot,
    ) -> Option<(String, String, &'static str)> {
        match slot {
            TypedSlot::Instrument(index) => {
                let kind = self.instruments.get(index)?.kind;
                kind.type_block()?;
                let content = match kind {
                    InstrumentType::Sampler => " Samples and stamps stay.",
                    InstrumentType::Drum | InstrumentType::MidiDrum => " Stamps stay.",
                    _ => "",
                };
                Some((
                    format!("I{}", index + 1),
                    super::derive_instrument_name(index, kind),
                    content,
                ))
            }
        }
    }
}
