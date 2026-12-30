use super::defaults::default_link_layer;
use super::modulation::tile_routing::{LayerLanes, TilePlace};
use super::state_link::{NativeLinkLayer, NativeParamMods};
use super::trigger_probability::{TileProbabilityMap, FULL_PROBABILITY_MAP};
use super::wheels::WheelPositions;
use super::TriggerProbabilityMode;
use platform_core::{NativeLayerEngine, TileTriggerIntent};
use serde_json::Value;

pub(super) struct NativeLayer {
    pub(super) behavior_id: String,
    pub(super) name: String,
    pub(super) auto_name: bool,
    pub(super) seeded: bool,
    /// Whose sound it listens to, for a behavior that does.
    pub(super) listen_to: super::sound_listening::ListenTo,
    pub(super) behavior_config: Value,
    /// The settings of the behaviors this layer played and is not playing now.
    pub(super) behavior_memory: super::type_memory::TypeMemory,
    pub(super) engine: NativeLayerEngine,
    pub(super) link: NativeLinkLayer,
    /// The page the player picked, and the swung pulse it plays from.
    pub(super) waiting_page: Option<((usize, usize), u64)>,
    pub(super) param_mods: NativeParamMods,
    /// Where the wheels of the keyboard on its channel stand.
    pub(super) wheels: WheelPositions,
    /// The tile it last played a note from, whose filter lanes a wheel moves together with its own and
    /// that a wheel at rest leaves the filter to; kept only while one of them may need it.
    pub(super) played_tile: Option<TilePlace>,
    pub(super) trigger_probability_map: TileProbabilityMap,
    pub(super) trigger_gate_restore_mode: Option<TriggerProbabilityMode>,
    /// The pitch mapping the layer last played with; a change releases its instruments' keys.
    pub(super) pitch_mapping: Option<super::pitch_mapping_change::PitchMapping>,
    /// The last note each lane of a mono scan played.
    pub(super) mono_lanes: super::scan_lanes::MonoLanes,
    /// The instruments, as a bit mask, a drain reached from a step's modulation releases at the
    /// layer's next step.
    pub(super) pending_drain: Option<u16>,
    pub(super) pending_drain_spares: super::player::Spares,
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
            listen_to: super::sound_listening::ListenTo::start_of(engine.behavior()),
            behavior_config,
            behavior_memory: Default::default(),
            engine,
            link: default_link_layer(index),
            waiting_page: None,
            param_mods: NativeParamMods::default(),
            wheels: WheelPositions::default(),
            played_tile: None,
            trigger_probability_map: FULL_PROBABILITY_MAP,
            trigger_gate_restore_mode: None,
            pitch_mapping: None,
            mono_lanes: Default::default(),
            pending_drain: None,
            pending_drain_spares: super::player::Spares::Nothing,
        }
    }

    /// Remembers the tile of `intent`, which it plays a note from.
    pub(super) fn note_played_tile(&mut self, intent: &TileTriggerIntent) {
        if self.keeps_played_tile() {
            self.played_tile = Some(TilePlace::of_intent(intent));
        }
    }

    /// Whether a wheel has moved or a tile moves its filter.
    pub(super) fn keeps_played_tile(&self) -> bool {
        let (x, y, intensity) = (&self.link.x, &self.link.y, &self.link.intensity);
        self.wheels.moved()
            || [
                &x.filter_cutoff,
                &x.filter_resonance,
                &y.filter_cutoff,
                &y.filter_resonance,
            ]
            .into_iter()
            .chain([&intensity.filter_cutoff, &intensity.filter_resonance])
            .any(|lane| lane.enabled)
    }

    /// Its value lanes as they play now.
    pub(super) fn lanes(&self) -> LayerLanes<'_> {
        LayerLanes {
            link: &self.link,
            wheels: self.wheels.moved().then_some(&self.wheels),
        }
    }
}
