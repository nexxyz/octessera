use crate::native_menu::{sample_slot_playback_item, NativeMenuItem};

use super::aux_generated_behavior_turn::{parse_generated_value, turned_value};
use super::menu_apply::fast_values::parse_indexed_key;
use super::{InstrumentType, NativeRunner};

impl NativeRunner {
    /// The Start or Loop row of a Sampler slot the Sampler does not show, built from the stored
    /// playback, so a binding to it reads and turns it while another slot is selected.
    pub(super) fn hidden_sample_slot_item(&self, key: &str) -> Option<NativeMenuItem> {
        let (index, suffix) = parse_indexed_key(key.strip_prefix("instruments.")?)?;
        let instrument = self.instruments.get(index)?;
        let (slot, field) = suffix.strip_prefix("sample.slots.")?.split_once('.')?;
        let slot = slot.parse::<usize>().ok()?;
        if instrument.kind != InstrumentType::Sampler || slot == instrument.selected_sample_slot {
            return None;
        }
        sample_slot_playback_item(
            &format!("instruments.{index}.sample.slots.{slot}"),
            instrument.sample_playback.get(slot)?,
            field,
        )
    }

    /// Turns a hidden slot's Start or Loop one detent as its row would; its new value, `None`
    /// when `key` is no such row.
    pub(super) fn turn_hidden_sample_slot(
        &mut self,
        key: &str,
        delta: i8,
        coarse: bool,
    ) -> Option<String> {
        let item = self.hidden_sample_slot_item(key)?;
        let (value, changed) = turned_value(item.value, delta, coarse)?;
        if changed {
            let (index, suffix) = parse_indexed_key(key.strip_prefix("instruments.")?)?;
            let next = parse_generated_value(&value);
            let mut deltas = std::collections::BTreeMap::new();
            if self.apply_param_binding_value(key, next.clone(), &mut deltas) {
                self.send_edited_sample_slot_playback(index, key, suffix, Some(next));
            }
        }
        Some(value)
    }
}
