use super::defaults::default_link_layer;
use super::state_link::{NativeLinkLayer, NativeParamMods};
use super::trigger_probability::{TileProbabilityMap, FULL_PROBABILITY_MAP};
use super::TriggerProbabilityMode;
use platform_core::NativeLayerEngine;
use serde_json::Value;

pub(super) struct NativeLayer {
    pub(super) behavior_id: String,
    pub(super) name: String,
    pub(super) auto_name: bool,
    pub(super) seeded: bool,
    pub(super) behavior_config: Value,
    /// The settings of the behaviors this layer played and is not playing now.
    pub(super) behavior_memory: super::type_memory::TypeMemory,
    pub(super) engine: NativeLayerEngine,
    /// The Link the layer plays; `waiting_scan`, `waiting_step_rate` and `waiting_page` hold what the
    /// player set for its next beat or bar.
    pub(super) link: NativeLinkLayer,
    pub(super) waiting_scan: Option<super::change_at::WaitingScan>,
    pub(super) waiting_step_rate: Option<u32>,
    pub(super) waiting_page: Option<(usize, usize)>,
    pub(super) param_mods: NativeParamMods,
    pub(super) trigger_probability_map: TileProbabilityMap,
    pub(super) trigger_gate_restore_mode: Option<TriggerProbabilityMode>,
    /// The pitch mapping the layer last played with; a change releases its instruments' keys.
    pub(super) pitch_mapping: Option<super::pitch_mapping_change::PitchMapping>,
    /// The last note each lane of a mono scan played.
    pub(super) mono_lanes: super::scan_lanes::MonoLanes,
    /// The instruments, as a bit mask, a drain reached from a step's modulation releases at the
    /// layer's next step.
    pub(super) pending_drain: Option<u16>,
    pub(super) pending_drain_spares: super::held_keys::Spares,
}

impl NativeLayer {
    pub(super) fn new(
        index: usize,
        behavior_id: &str,
        behavior_config: Value,
        engine: NativeLayerEngine,
    ) -> Self {
        Self {
            behavior_id: behavior_id.into(),
            name: super::behavior_menu::behavior_display_label(behavior_id),
            auto_name: true,
            seeded: false,
            behavior_config,
            behavior_memory: Default::default(),
            engine,
            link: default_link_layer(index),
            waiting_scan: None,
            waiting_step_rate: None,
            waiting_page: None,
            param_mods: NativeParamMods::default(),
            trigger_probability_map: FULL_PROBABILITY_MAP,
            trigger_gate_restore_mode: None,
            pitch_mapping: None,
            mono_lanes: Default::default(),
            pending_drain: None,
            pending_drain_spares: super::held_keys::Spares::Nothing,
        }
    }
}
