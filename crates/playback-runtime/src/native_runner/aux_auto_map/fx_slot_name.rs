use super::super::NativeRunner;
use crate::native_menu::format_values::fx_type_short_label;

impl NativeRunner {
    /// The short name of the bus or Global FX slot a key sits in: its effect (`Rvb`), with the slot
    /// number when another slot of the same owner holds that effect too (`Dly1`, `Dly3`), or the
    /// slot number alone (`S2`) for the slot's own Type row and while the slot's effect has no
    /// such row.
    pub(in crate::native_runner) fn aux_fx_slot_name(&self, key: &str) -> Option<String> {
        let (types, index, row) = self.fx_slot_of_key(key)?;
        let fx_type = *types.get(index)?;
        let slot = index + 1;
        if row == "type" || self.aux_key_target_label(key).is_none() {
            return Some(format!("S{slot}"));
        }
        let short = fx_type_short_label(fx_type);
        Some(
            if types.iter().filter(|other| **other == fx_type).count() > 1 {
                format!("{short}{slot}")
            } else {
                short.into()
            },
        )
    }

    /// The FX types of the slots that hold `key`'s slot, its index among them and the row under
    /// the slot.
    fn fx_slot_of_key<'key>(&self, key: &'key str) -> Option<(Vec<&str>, usize, &'key str)> {
        if let Some(rest) = key.strip_prefix("mixer.master.slots.") {
            let (index, row) = rest.split_once('.')?;
            let types = self.global_fx_slots.iter().map(String::as_str).collect();
            return Some((types, index.parse().ok()?, row));
        }
        let (bus, rest) = key.strip_prefix("mixer.buses.")?.split_once('.')?;
        let (slot, row) = rest.strip_prefix("slot")?.split_once('.')?;
        let bus = self.fx_buses.get(bus.parse::<usize>().ok()?)?;
        let types = bus.slots.iter().map(|slot| slot.fx_type.as_str()).collect();
        Some((types, slot.parse::<usize>().ok()?.checked_sub(1)?, row))
    }
}
