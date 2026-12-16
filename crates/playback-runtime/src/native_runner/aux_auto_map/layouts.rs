use super::super::aux_auto_map::{aux_auto_map, AuxAutoMap, ResolvedAuxSlot};
use super::super::play_pages::{ActivePlayMode, PlayMode};
use super::super::*;
use super::instrument_layouts::{
    instrument_amp_auto_map, instrument_drum_velocity_auto_map, instrument_drum_voice_auto_map,
    instrument_envelope_auto_map, instrument_filter_auto_map, instrument_fm_tone_auto_map,
    instrument_mixer_auto_map, instrument_oscillator_auto_map, instrument_pluck_string_auto_map,
    instrument_sample_auto_map,
};
use crate::native_menu::section_labels::{LINK_LABEL, PLAY_LABEL};
use crate::native_menu::PlatformAction;
use crate::native_runner::play_fx::config::play_fx_param_key;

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
            || self
                .active_behavior_setting(key)
                .is_some_and(|(layer, _)| layer == self.active_layer_index)
    }

    fn behavior_auto_map(&self) -> AuxAutoMap {
        let layer_prefix = format!(
            "layers.{}.build.{}",
            self.active_layer_index,
            self.active_behavior().id()
        );
        match self.active_behavior().id() {
            "life" => self.with_step_rate([
                Some(self.turn_slot(format!("{layer_prefix}.randomCellsPerTick"), "Count")),
                Some(self.turn_press_slot(
                    format!("{layer_prefix}.randomTickInterval"),
                    "Interval",
                    NativeMenuAction::BehaviorAction("spawnRandom".into()),
                    "Spawn",
                )),
                Some(self.turn_press_slot(
                    format!("{layer_prefix}.gliderSpawnInterval"),
                    "Interval",
                    NativeMenuAction::BehaviorAction("spawnGlider".into()),
                    "Glider",
                )),
            ]),
            "brain" => self.with_step_rate([
                Some(self.turn_slot(format!("{layer_prefix}.randomSeedCells"), "Count")),
                Some(self.turn_press_slot(
                    format!("{layer_prefix}.seedInterval"),
                    "Interval",
                    NativeMenuAction::BehaviorAction("seedRandom".into()),
                    "Seed",
                )),
                Some(self.turn_slot(format!("{layer_prefix}.fireThreshold"), "Thresh")),
            ]),
            "ant" => self.with_step_rate([
                Some(self.turn_slot(format!("{layer_prefix}.maxAnts"), "Count")),
                Some(self.turn_press_slot(
                    format!("{layer_prefix}.autoSpawnInterval"),
                    "Interval",
                    NativeMenuAction::BehaviorAction("spawnAnt".into()),
                    "Spawn",
                )),
                None,
            ]),
            "bounce" => self.with_step_rate([
                Some(self.turn_slot(format!("{layer_prefix}.maxBalls"), "Count")),
                Some(self.turn_press_slot(
                    format!("{layer_prefix}.spawnInterval"),
                    "Interval",
                    NativeMenuAction::BehaviorAction("addBall".into()),
                    "Add",
                )),
                None,
            ]),
            "shapes" => self.with_step_rate([
                Some(self.turn_slot(format!("{layer_prefix}.lifespan"), "Life")),
                Some(self.turn_press_slot(
                    format!("{layer_prefix}.autoPulseInterval"),
                    "Interval",
                    NativeMenuAction::BehaviorAction("spawnPulse".into()),
                    "Spawn",
                )),
                Some(self.turn_slot(format!("{layer_prefix}.pulseShape"), "Shape")),
            ]),
            "raindrops" => self.with_step_rate([
                Some(self.turn_slot(format!("{layer_prefix}.splashRadius"), "Splash")),
                Some(self.turn_press_slot(
                    format!("{layer_prefix}.autoDropInterval"),
                    "Interval",
                    NativeMenuAction::BehaviorAction("dropNow".into()),
                    "Drop",
                )),
                None,
            ]),
            "dla" => self.with_step_rate([
                Some(self.turn_press_slot(
                    format!("{layer_prefix}.spawnInterval"),
                    "Interval",
                    NativeMenuAction::BehaviorAction("seedCluster".into()),
                    "Seed",
                )),
                None,
                None,
            ]),
            "twinkle" => self.with_step_rate([
                Some(self.turn_slot(format!("{layer_prefix}.density"), "Density")),
                Some(self.press_slot(
                    NativeMenuAction::BehaviorAction("reseedStars".into()),
                    "Reseed",
                )),
                Some(self.press_slot(
                    NativeMenuAction::BehaviorAction("clearStars".into()),
                    "Clear",
                )),
            ]),
            "keys" => self.with_step_rate([
                Some(self.turn_slot(format!("{layer_prefix}.quantize"), "Quantize")),
                None,
                None,
            ]),
            "looper" => self.with_step_rate([
                Some(self.turn_press_slot(
                    format!("{layer_prefix}.length"),
                    "Length",
                    NativeMenuAction::BehaviorAction("toggleMode".into()),
                    "Punch",
                )),
                Some(self.press_slot(
                    NativeMenuAction::BehaviorAction("clearLoop".into()),
                    "Clear",
                )),
                None,
            ]),
            "sequencer" => self.with_step_rate([
                Some(self.turn_slot(format!("{layer_prefix}.pageX"), "Page X")),
                Some(self.turn_slot(format!("{layer_prefix}.pageY"), "Page Y")),
                Some(self.turn_slot(format!("{layer_prefix}.advanceSteps"), "Advance")),
            ]),
            "none" => AuxAutoMap::default(),
            _ => aux_auto_map([Some(self.turn_slot("algorithmStep".into(), "Step"))]),
        }
    }

    fn with_step_rate(&self, trailing: [Option<ResolvedAuxSlot>; 3]) -> AuxAutoMap {
        let [first, second, third] = trailing;
        aux_auto_map([
            Some(self.turn_slot("algorithmStep".into(), "Step")),
            first,
            second,
            third,
        ])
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
