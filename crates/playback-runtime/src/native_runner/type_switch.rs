//! What a typed slot's type switch and its Defaults row do beyond the slot itself: bindings to
//! the type the slot left stay saved but do nothing, and a toast counts them.

use super::fx_timing_params::audio_params_for_fx;
use super::play_fx::config::PlayFxConfig;
use super::{fx_default_params, InstrumentType, NativeRunner, Value};
use crate::native_menu::format_values::{format_display_value, fx_type_label, title_case};
use crate::native_menu::{NativeMenuAction, TypedSlot};
use crate::protocol::RuntimeAudioCommand;

/// An FX type's label, `None` for an empty slot.
fn fx_label(fx_type: &str) -> Option<String> {
    (fx_type != "none").then(|| fx_type_label(fx_type).to_string())
}

fn play_fx_label(fx_type: &str) -> Option<String> {
    (fx_type != "none").then(|| title_case(&format_display_value(Some("play.fx.type"), fx_type)))
}

impl NativeRunner {
    /// Every saved binding whose key sits under `prefix`: Aux and Shift-Aux turns, CC In, Link
    /// LFOs, Play XY, layer X/Y and Intensity slots, Faders sliders and Faders tiles.
    pub(super) fn bindings_under(&self, prefix: &str) -> usize {
        let param_keys = self
            .layers
            .iter()
            .flat_map(|layer| {
                let mods = &layer.param_mods;
                mods.x.iter().chain(&mods.y).chain(&mods.intensity)
            })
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

    /// After the slot whose keys start with `slot_prefix` switched from `old_type` to `new_type`:
    /// toasts how many bindings the old type left inactive, and lands the values sources hold
    /// for the new type's keys.
    pub(super) fn finish_type_switch(
        &mut self,
        slot_prefix: &str,
        old_type: Option<&str>,
        new_type: Option<String>,
    ) {
        let inactive = old_type.map_or(0, |old| {
            self.bindings_under(&format!("{slot_prefix}{old}."))
        });
        self.show_type_switch_toast(None, inactive);
        if let Some(new_type) = new_type {
            self.land_held_values_under(&format!("{slot_prefix}{new_type}."));
        }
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
            TypedSlot::BusFx { bus, slot } => self.reset_bus_fx_to_defaults(bus, slot),
            TypedSlot::MasterFx(slot) => self.reset_master_fx_to_defaults(slot),
            TypedSlot::PlayFx => self.reset_play_fx_to_defaults(),
            TypedSlot::Behavior(layer) => self.reset_behavior_to_defaults(layer),
        };
        if let Some(label) = label {
            self.show_toast(format!("Defaults: {label}"));
        }
    }

    /// Words the open Defaults question of layer `layer`'s behavior again, as a setting its world
    /// can't take in place moved under it (an LFO, a CC) and may have changed what restarts.
    pub(super) fn refresh_behavior_defaults_question(&mut self, layer: usize) {
        let action = NativeMenuAction::TypeDefaults(TypedSlot::Behavior(layer));
        if self
            .display
            .confirm_dialog
            .as_ref()
            .is_none_or(|dialog| dialog.action != action)
        {
            return;
        }
        if let Some(fresh) = self.confirmation_for_action(&action) {
            if let Some(dialog) = &mut self.display.confirm_dialog {
                dialog.lines = fresh.lines;
            }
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
                    InstrumentType::Drum => " Stamps stay.",
                    InstrumentType::Midi => " Enabled and Channel stay.",
                    InstrumentType::MidiDrum => " Stamps, Enabled and Channel stay.",
                    _ => "",
                };
                Some((
                    format!("I{}", index + 1),
                    super::derive_instrument_name(index, kind),
                    content,
                ))
            }
            TypedSlot::BusFx { bus, slot } => {
                let fx_type = &self.fx_buses.get(bus)?.slots.get(slot)?.fx_type;
                Some((
                    format!("B{} Slot {}", bus + 1, slot + 1),
                    fx_label(fx_type)?,
                    "",
                ))
            }
            TypedSlot::MasterFx(slot) => {
                let fx_type = self.global_fx_slots.get(slot)?;
                Some((format!("Global Slot {}", slot + 1), fx_label(fx_type)?, ""))
            }
            TypedSlot::PlayFx => Some((
                "Play FX".into(),
                play_fx_label(&self.play_fx_selected.fx_type)?,
                " Stamped tiles stay.",
            )),
            TypedSlot::Behavior(layer) => {
                let behavior_id = &self.layers.get(layer)?.behavior_id;
                (behavior_id != "none").then(|| {
                    let hand_made = platform_core::get_native_behavior(behavior_id)
                        .is_some_and(platform_core::NativeBehavior::is_hand_made);
                    let (changes, in_place) = self.behavior_defaults_change(layer);
                    let defaults = Value::Object(changes.into_iter().collect());
                    let world = if in_place {
                        " The world stays."
                    } else if hand_made {
                        " The world restarts; the pattern stays."
                    } else if has_pattern_edits(self.layers[layer].engine.state())
                        && self.restart_keeps_pattern_edits(layer, &defaults)
                    {
                        " The world restarts; your edits stay."
                    } else {
                        " The world restarts."
                    };
                    (
                        format!("L{}", layer + 1),
                        super::behavior_menu::behavior_display_label(behavior_id),
                        world,
                    )
                })
            }
        }
    }

    /// Bus `bus`'s FX slot `slot` takes its type's default params; `None` when it is empty.
    fn reset_bus_fx_to_defaults(&mut self, bus: usize, slot: usize) -> Option<String> {
        let fx_slot = self.fx_buses.get_mut(bus)?.slots.get_mut(slot)?;
        let label = fx_label(&fx_slot.fx_type)?;
        fx_slot.params = fx_default_params(&fx_slot.fx_type);
        let (fx_type, params) = (fx_slot.fx_type.clone(), fx_slot.params.clone());
        self.queue_audio_command(RuntimeAudioCommand::SetFxBusSlot {
            bus_index: bus,
            slot_index: slot,
            generation: 0,
            fx_type: fx_type.clone(),
            params: audio_params_for_fx(&fx_type, &params),
        });
        self.rebase_modulation_keys_under(&format!(
            "mixer.buses.{bus}.slot{}.{fx_type}.",
            slot + 1
        ));
        self.show_fx_slot_param_rows(bus, slot, &fx_type, &params);
        self.mark_fast_autosave_dirty();
        Some(label)
    }

    /// Global FX slot `slot` takes its type's default params; `None` when it is empty.
    fn reset_master_fx_to_defaults(&mut self, slot: usize) -> Option<String> {
        let fx_type = self.global_fx_slots.get(slot)?.clone();
        let label = fx_label(&fx_type)?;
        let params = fx_default_params(&fx_type);
        *self.global_fx_params.get_mut(slot)? = params.clone();
        self.queue_audio_command(RuntimeAudioCommand::SetGlobalFxSlot {
            slot_index: slot,
            generation: 0,
            fx_type: fx_type.clone(),
            params: audio_params_for_fx(&fx_type, &params),
        });
        self.rebase_modulation_keys_under(&format!("mixer.master.slots.{slot}.{fx_type}."));
        self.show_global_fx_slot_type(slot);
        self.mark_fast_autosave_dirty();
        Some(label)
    }

    /// The Play FX editor's type takes its default params; `None` when it is `none`. A held
    /// effect of that type plays them at once; stamped tiles keep theirs.
    fn reset_play_fx_to_defaults(&mut self) -> Option<String> {
        let fx_type = self.play_fx_selected.fx_type.clone();
        let label = play_fx_label(&fx_type)?;
        let defaults = PlayFxConfig::with_params(&fx_type, "master", &Value::Null).params;
        self.play_fx_selected.params = defaults.clone();
        for param in defaults.keys() {
            self.update_held_play_fx_param(param);
        }
        self.rebase_modulation_keys_under(&format!("play.fx.{fx_type}."));
        self.with_menu_config(|menu, config| menu.show_play_fx_rows(config));
        self.mark_fast_autosave_dirty();
        Some(label)
    }

    /// Layer `layer`'s behavior takes back the default of each setting that differs from it, as
    /// a settings edit would set it, so the world keeps going unless one of them cannot change in
    /// place; `None` without a behavior.
    fn reset_behavior_to_defaults(&mut self, layer: usize) -> Option<String> {
        let behavior_id = self.layers.get(layer)?.behavior_id.clone();
        if behavior_id == "none" {
            return None;
        }
        let (deltas, _) = self.behavior_defaults_change(layer);
        if let Err(error) = self.apply_layer_behavior_config_deltas(layer, &deltas) {
            self.show_toast(error);
            return None;
        }
        Some(super::behavior_menu::behavior_display_label(&behavior_id))
    }
}

/// Whether a pattern world holds tiles pressed by hand.
fn has_pattern_edits(state: &platform_core::NativeBehaviorState) -> bool {
    matches!(state, platform_core::NativeBehaviorState::Pattern(state) if !state.edits.is_empty())
}
