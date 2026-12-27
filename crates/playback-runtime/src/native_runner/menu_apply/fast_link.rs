use super::super::action_bindings::BindingTarget;
use super::super::modulation::source::ModulationAxis;
use super::super::{menu_apply::fast_values::parse_indexed_key, NativeRunner};

impl NativeRunner {
    pub(super) fn apply_link_menu_key_fast(&mut self, key: &str) -> Option<bool> {
        if let Some(rest) = key.strip_prefix("linkLfos.") {
            let (index, suffix) = parse_indexed_key(rest)?;
            if suffix == "target.rangeMin" || suffix == "target.rangeMax" {
                return None;
            }
            let switched_on =
                suffix == "enabled" && self.menu.value_for_key(key).as_deref() == Some("true");
            let lfo = self.link_lfos.get_mut(index)?;
            if switched_on && lfo.target.is_none() {
                self.menu.set_bool_value_for_key(key, false);
                self.show_toast(format!("LFO{}: No binding", index + 1));
                return Some(true);
            }
            let previous_period = lfo.period.clone();
            let changed = super::link_fx::apply_link_lfo_slot_menu_state(
                &self.menu,
                lfo,
                &format!("linkLfos.{index}"),
            );
            if lfo.period != previous_period {
                lfo.phase_pulses =
                    rescaled_lfo_phase(lfo.phase_pulses, &previous_period, &lfo.period);
            }
            let enabled = lfo.enabled;
            self.menu
                .set_bool_value_for_key(&format!("linkLfos.{index}.enabled"), enabled);
            if changed {
                self.rebase_and_recompose_modulation_key(key);
                self.mark_fast_autosave_dirty();
                if let Err(error) = self.process_dirty_modulation_step(false) {
                    self.show_modulation_unavailable(&error);
                }
            }
            return Some(true);
        }
        let rest = key.strip_prefix("layers.")?;
        let (index, suffix) = parse_indexed_key(rest)?;
        if let Some(lane) = suffix.strip_prefix("paramMods.") {
            return Some(self.fast_param_mod_invert_key(index, lane, key));
        }
        let slot = self.layers.get_mut(index)?;
        let before = super::super::link_retarget::LinkRouting::of(&slot.link);
        let playing = slot.open_link();
        let layer = &mut slot.link;
        let prefix = format!("layers.{index}.link");
        let changed = super::link_fx::apply_link_menu_group(
            &self.menu,
            layer,
            &prefix,
            suffix.strip_prefix("link.").unwrap_or_default(),
        );
        if changed != Some(true) {
            self.settle_scan(index, playing);
        } else {
            if ["link.scanMode", "link.scanSections"].contains(&suffix) {
                self.menu.show_link_scanning_rows(index, layer);
            }
            if suffix == "link.arp.mode" {
                self.menu.show_link_arp_rows(index, &layer.arp);
            }
            if ["link.x.", "link.y.", "link.intensity."]
                .iter()
                .any(|group| suffix.starts_with(group))
                && suffix.ends_with(".enabled")
            {
                self.menu.show_link_axis_rows(index, layer);
            }
            // A Custom Arp's Degrees decide which scale rows Stamp mode shows.
            if ["link.pitch.mode", "link.arp.mode", "link.arp.degrees"].contains(&suffix) {
                self.menu.show_note_mapping_rows(index, layer);
            }
            if suffix.starts_with("link.delayStamps.") {
                self.show_delay_stamp_values(index);
            }
            if suffix == "link.seeded" {
                self.restart_link_random_stream(index);
            }
            self.settle_scan(index, playing);
            self.apply_link_change(index, before);
            if index == self.active_layer_index {
                self.refresh_active_mapping_config();
                self.refresh_active_interpretation_profile();
            }
            self.rebase_and_recompose_modulation_key(key);
            self.mark_fast_autosave_dirty();
        }
        changed.map(|_| true)
    }

    fn fast_param_mod_invert_key(&mut self, layer: usize, lane: &str, key: &str) -> bool {
        let Some((axis, slot)) = lane
            .strip_suffix(".invert")
            .and_then(|lane| lane.split_once('.'))
        else {
            return false;
        };
        let Some(axis) = ModulationAxis::from_wire_name(axis) else {
            return false;
        };
        let Ok(slot) = slot.parse() else {
            return false;
        };
        self.fast_binding_invert_key(BindingTarget::LayerAxis { layer, axis, slot }, key)
    }
}

/// The same point of the wave in the new period, so a period change does not jump the LFO.
pub(in crate::native_runner) fn rescaled_lfo_phase(phase: u32, previous: &str, next: &str) -> u32 {
    let previous = u64::from(crate::timing_units::lfo_period_pulses(previous).max(1));
    let next = u64::from(crate::timing_units::lfo_period_pulses(next).max(1));
    ((u64::from(phase) * next + previous / 2) / previous % next) as u32
}
