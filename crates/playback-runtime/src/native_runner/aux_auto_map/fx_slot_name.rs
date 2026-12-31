use super::super::NativeRunner;
use crate::native_menu::format_values::fx_type_short_label;

impl NativeRunner {
    /// The short name of the bus or Global FX slot a key sits in: the effect the key names
    /// (`Rvb`), with the slot number when another slot of the same owner plays that effect
    /// (`Dly1`, `Dly3`), or the slot number alone (`S2`) for the slot's own Type row.
    pub(in crate::native_runner) fn aux_fx_slot_name(&self, key: &str) -> Option<String> {
        let (types, index, row) = self.fx_slot_of_key(key)?;
        let slot = index + 1;
        let Some((fx_type, _)) = row.split_once('.') else {
            return Some(format!("S{slot}"));
        };
        let short = fx_type_short_label(fx_type);
        let shared = types
            .iter()
            .enumerate()
            .any(|(other, kind)| other != index && *kind == fx_type);
        Some(if shared {
            format!("{short}{slot}")
        } else {
            short.into()
        })
    }

    /// The FX types of the slots that hold `key`'s slot, its index among them and the row under
    /// the slot.
    fn fx_slot_of_key<'key>(&self, key: &'key str) -> Option<(Vec<&str>, usize, &'key str)> {
        if let Some(rest) = key.strip_prefix("mixer.master.slots.") {
            let (index, row) = rest.split_once('.')?;
            let slots = self.global_fx.iter();
            let types = slots.map(|slot| slot.fx_type.as_str()).collect();
            return Some((types, index.parse().ok()?, row));
        }
        let (bus, rest) = key.strip_prefix("mixer.buses.")?.split_once('.')?;
        let (slot, row) = rest.strip_prefix("slot")?.split_once('.')?;
        let bus = self.fx_buses.get(bus.parse::<usize>().ok()?)?;
        let types = bus.slots.iter().map(|slot| slot.fx_type.as_str()).collect();
        Some((types, slot.parse::<usize>().ok()?.checked_sub(1)?, row))
    }
}
