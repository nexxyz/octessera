use super::super::aux_auto_map::{aux_auto_map, AuxAutoMap};
use super::super::play_pages::{ActivePlayMode, PlayMode};
use super::super::*;
use super::instrument_layouts::{
    instrument_amp_auto_map, instrument_drum_velocity_auto_map, instrument_drum_voice_auto_map,
    instrument_envelope_auto_map, instrument_filter_auto_map, instrument_fm_tone_auto_map,
    instrument_mixer_auto_map, instrument_oscillator_auto_map, instrument_pluck_string_auto_map,
    instrument_sample_auto_map,
};
use super::layout_file::aux_layouts;
use crate::native_menu::section_labels::{LINK_LABEL, PLAY_LABEL};
use crate::native_menu::PlatformAction;
use crate::native_runner::play_fx::config::play_fx_param_key;
use crate::native_runner::sound_listening::listen_to_key;

impl NativeRunner {
    pub(in crate::native_runner) fn resolve_aux_auto_map(
        &self,
        path: &str,
        selected_key: Option<&str>,
        selected_action: Option<&NativeMenuAction>,
    ) -> AuxAutoMap {
        if !self.aux_auto_map_enabled || self.grid_assign.is_some() || path.contains(LINK_LABEL) {
            return AuxAutoMap::default();
        }

        if path.contains(PLAY_LABEL)
            && (selected_key.is_some_and(|key| play_fx_param_key(key).is_some())
                || selected_action
                    .map(|action| {
                        matches!(
                            action,
                            NativeMenuAction::PlatformEffect(PlatformAction::PlayFxMap)
                        )
                    })
                    .unwrap_or(false))
        {
            return self.play_fx_auto_map();
        }

        if let Some(key) = selected_key {
            if self.is_behavior_auto_map_key(key) {
                return self.behavior_auto_map();
            }
            if let Some(slot) = self.instrument_auto_map(key) {
                return slot;
            }
            if let Some(slot) = self.fx_slot_auto_map(key) {
                return slot;
            }
        }

        if matches!(selected_action, Some(NativeMenuAction::BehaviorAction(_))) {
            return self.behavior_auto_map();
        }

        match selected_action {
            Some(NativeMenuAction::PlatformEffect(PlatformAction::SampleAssign {
                instrument_slot,
                sample_slot,
            })) => return self.sample_action_auto_map(*instrument_slot, *sample_slot),
            Some(NativeMenuAction::PlatformEffect(PlatformAction::PlayFxMap)) => {
                return self.play_fx_auto_map();
            }
            _ => {}
        }

        AuxAutoMap::default()
    }

    /// The performance view's auto map: the active Play page's layout where it has one (Play
    /// FX), otherwise the active layer's behavior layout.
    pub(super) fn performance_view_auto_aux_map(&self) -> AuxAutoMap {
        if !self.aux_auto_map_enabled || self.grid_assign.is_some() {
            AuxAutoMap::default()
        } else if self.active_play_mode == ActivePlayMode::Page(PlayMode::Fx) {
            self.play_fx_auto_map()
        } else {
            self.behavior_auto_map()
        }
    }

    fn is_behavior_auto_map_key(&self, key: &str) -> bool {
        key == "algorithmStep"
            || key == "behaviorId"
            || key == listen_to_key(self.active_layer_index)
            || self
                .active_behavior_setting(key)
                .is_some_and(|(layer, _)| layer == self.active_layer_index)
    }

    fn behavior_auto_map(&self) -> AuxAutoMap {
        let behavior_id = self.active_behavior().id();
        if behavior_id == "none" {
            return AuxAutoMap::default();
        }
        let step_rate = self.turn_slot("algorithmStep".into(), "Step");
        let mut map = aux_auto_map([Some(step_rate)]);
        if self.active_behavior().hears().is_some() {
            map[1] = Some(self.turn_slot(listen_to_key(self.active_layer_index), "Listen"));
        }
        if let Some(layout) = aux_layouts().behaviors.get(behavior_id) {
            let prefix = format!("layers.{}.build.{behavior_id}.", self.active_layer_index);
            for (slot, entry) in map[1..].iter_mut().zip(layout) {
                *slot = Some(entry.resolve(|row| [&prefix, row].concat()));
            }
        }
        map
    }

    fn instrument_auto_map(&self, key: &str) -> Option<AuxAutoMap> {
        let (index, field) = parse_instrument_binding_key(key)?;
        let prefix = format!("instruments.{index}");
        instrument_filter_auto_map(self, field, &prefix)
            .or_else(|| instrument_envelope_auto_map(self, field, &prefix))
            .or_else(|| instrument_oscillator_auto_map(self, field, &prefix))
            .or_else(|| instrument_amp_auto_map(self, field, &prefix))
            .or_else(|| instrument_fm_tone_auto_map(self, field, &prefix))
            .or_else(|| instrument_pluck_string_auto_map(self, field, &prefix))
            .or_else(|| instrument_drum_voice_auto_map(self, index, field, &prefix))
            .or_else(|| instrument_drum_velocity_auto_map(self, field, &prefix))
            .or_else(|| instrument_sample_auto_map(self, index, field, &prefix))
            .or_else(|| instrument_mixer_auto_map(self, field, &prefix))
    }

    fn sample_action_auto_map(&self, instrument_slot: usize, sample_slot: usize) -> AuxAutoMap {
        let prefix = format!("instruments.{instrument_slot}.sample");
        aux_auto_map([
            Some(self.turn_press_slot(
                format!("{prefix}.selectedSlot"),
                "Slot",
                NativeMenuAction::PlatformEffect(PlatformAction::SampleAssign {
                    instrument_slot,
                    sample_slot: sample_slot.min(SAMPLE_SLOT_COUNT - 1),
                }),
                "Assign",
            )),
            Some(self.turn_slot(format!("{prefix}.tuneSemis"), "Tune")),
            Some(self.turn_slot(format!("{prefix}.baseVelocity"), "Base")),
            Some(self.turn_slot(format!("{prefix}.velocityLevelsEnabled"), "Levels")),
            Some(self.turn_slot(format!("{prefix}.amp.gainPct"), "Gain")),
        ])
    }
}
