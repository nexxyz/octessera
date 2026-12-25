use super::super::{
    aux_turn_binding_spec, param_binding_spec_from_native, NativeParamBinding, NativeRunner,
};
use crate::native_menu::{NativeParamBindingSpec, FADER_TILE_TARGET};
use crate::native_runner::modulation::source::ModulationAxis;

impl NativeRunner {
    pub(super) fn apply_binding_range_key_fast(&mut self, key: &str) -> bool {
        let Some((target, suffix)) = key.rsplit_once('.') else {
            return false;
        };
        let is_min = match suffix {
            "rangeMin" => true,
            "rangeMax" => false,
            _ => return false,
        };
        let Some(value) = self.menu.number_for_key(key) else {
            return false;
        };
        self.set_param_binding_range_value(target, is_min, value);
        self.show_param_binding_target(target);
        true
    }

    pub(in crate::native_runner) fn show_param_binding_target(&mut self, target: &str) {
        let binding = self
            .param_binding_target_mut(target)
            .map(|binding| param_binding_spec_from_native(binding));
        self.show_binding_on_picker(target, binding);
    }

    /// Shows `binding` on picker `target` under the name its toasts give it, whatever label it
    /// was saved with.
    pub(in crate::native_runner) fn show_binding_on_picker(
        &mut self,
        target: &str,
        binding: Option<NativeParamBindingSpec>,
    ) {
        let binding = binding.map(|mut binding| {
            binding.label = Some(self.aux_key_label_with_target(&binding.key));
            binding
        });
        self.menu.show_param_binding(target, binding.as_ref());
    }

    /// Names every bound picker of a rebuilt menu as its toasts do.
    pub(in crate::native_runner) fn show_bound_pickers(&mut self) {
        self.name_bound_pickers(self.aux_target_parts(), |_| true);
    }

    /// Names the bound pickers of a behavior, FX slot type or instrument kind again that changed
    /// since they were named, whichever path changed it.
    pub(in crate::native_runner) fn show_bound_pickers_if_targets_changed(&mut self) {
        let named = self.display.bound_pickers_context.as_ref();
        if named.is_some_and(|(context, _)| *context == self.aux_target_context()) {
            return;
        }
        let parts = self.aux_target_parts();
        let kept = named.map_or(&[][..], |(_, parts)| parts);
        let changed: Vec<String> = parts
            .iter()
            .filter(|part| !kept.contains(part))
            .map(|(prefix, _)| prefix.clone())
            .collect();
        self.name_bound_pickers(parts, |key| {
            changed.iter().any(|prefix| key.starts_with(prefix))
        });
    }

    fn name_bound_pickers(&mut self, parts: Vec<(String, u64)>, names: impl Fn(&str) -> bool) {
        for (target, binding) in self.bound_pickers(names) {
            self.menu.show_param_binding(&target, Some(&binding));
        }
        self.display.bound_pickers_context = Some((self.aux_target_context(), parts));
    }

    /// Every bound picker whose key `names` takes, with its binding under the name its toasts
    /// give it.
    pub(in crate::native_runner) fn bound_pickers(
        &self,
        names: impl Fn(&str) -> bool,
    ) -> Vec<(String, NativeParamBindingSpec)> {
        let mut pickers = Vec::new();
        let mut add = |target: String, binding: Option<NativeParamBindingSpec>| {
            if let Some(mut binding) = binding.filter(|binding| names(&binding.key)) {
                binding.label = Some(self.aux_key_label_with_target(&binding.key));
                pickers.push((target, binding));
            }
        };
        let spec = |binding: &Option<NativeParamBinding>| {
            binding.as_ref().map(param_binding_spec_from_native)
        };
        for (layer, mods) in self
            .layers
            .iter()
            .map(|layer| &layer.param_mods)
            .enumerate()
        {
            for axis in ModulationAxis::ALL {
                let axis_name = axis.wire_name();
                for (slot, lane) in mods.slots(axis).iter().enumerate() {
                    add(format!("param:{layer}:{axis_name}:{slot}"), spec(lane));
                }
            }
        }
        add("xy:x".into(), spec(&self.xy.x_binding));
        add("xy:y".into(), spec(&self.xy.y_binding));
        for (slot, mapping) in self.midi_cc_mappings.iter().enumerate() {
            add(format!("midiCc.{slot}.target"), spec(&mapping.target));
        }
        for (column, sides) in self.faders.sliders.iter().enumerate() {
            for (field, side) in ["target", "shiftTarget"].into_iter().zip(sides) {
                add(format!("play.faders.{column}.{field}"), spec(side));
            }
        }
        for (index, lfo) in self.link_lfos.iter().enumerate() {
            add(format!("linkLfos.{index}.target"), spec(&lfo.target));
        }
        for (bank, shifted) in [("aux", false), ("shiftAux", true)] {
            for (index, binding) in self.aux_bindings_for_bank(shifted).iter().enumerate() {
                let key = binding
                    .as_ref()
                    .and_then(|binding| binding.turn_key.as_deref());
                add(
                    format!("{bank}:{index}:turn"),
                    key.map(aux_turn_binding_spec),
                );
            }
        }
        let tile_target = self.faders.draft.target.as_deref();
        add(
            FADER_TILE_TARGET.into(),
            tile_target.map(aux_turn_binding_spec),
        );
        pickers
    }

    /// Shows the Tile Map's parameter target on its picker.
    pub(in crate::native_runner) fn show_fader_tile_target(&mut self) {
        let spec = self
            .faders
            .draft
            .target
            .as_deref()
            .map(super::super::aux_turn_binding_spec);
        self.show_binding_on_picker(FADER_TILE_TARGET, spec);
    }
}
