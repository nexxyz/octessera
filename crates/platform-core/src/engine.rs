use crate::behavior::{BehaviorContext, BehaviorRenderModel, DeviceInput, StepPhase};
use crate::behavior_random::{LayerRandom, RandomSeed};
use crate::behaviors::{NativeBehavior, NativeBehaviorState};
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::{
    interpret_grid_step, interpret_scan_step, GridSnapshot, InterpretationProfile,
    TileTriggerIntent,
};
use crate::interpretation_scan::{compute_degree, mapping_tile};
use crate::mapping::{
    activate_tile_for_note, map_intents_to_musical_events, MappingConfig, TriggerAction,
};
use crate::MusicalEvent;
use crate::{PlayStyle, TileTriggerKind};
use serde_json::Value;
use tile_notes::TileNotes;
use transport_phase::SCAN_BAR_LEN;

#[derive(Clone, Debug, PartialEq)]
pub struct NativeLayerEngineConfig {
    pub behavior: NativeBehavior,
    pub behavior_config: Value,
    pub interpretation_profile: InterpretationProfile,
    pub mapping_config: MappingConfig,
    pub layer_index: usize,
    pub random_seed: Option<RandomSeed>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NativeTickResult {
    pub events: Vec<MusicalEvent>,
    pub mapped_intents: Vec<TileTriggerIntent>,
    pub event_intents: Vec<Option<TileTriggerIntent>>,
    /// The tiles the step plays live, as an input's: `Activate` down, `Deactivate` up.
    pub live_tiles: Vec<TileTriggerIntent>,
    /// In Stamp mode the step's Offs of unstamped tiles, which play no note.
    pub unstamped_offs: Vec<TileTriggerIntent>,
    pub model: BehaviorRenderModel,
}

/// Link Off events, each with the tile intent it came from.
pub type WaitingOffs = Vec<(MusicalEvent, Option<TileTriggerIntent>)>;

#[derive(Clone, Debug, PartialEq)]
pub struct NativeInputResult {
    /// The tiles the input plays at once, at their tile's own intensity: `Activate` a key going
    /// down, `Deactivate` its key-up. Each is the tile pressed, whichever tile's mapping it plays
    /// with; see `NativeLayerEngine::with_mapping_tile`.
    pub live_tiles: Vec<TileTriggerIntent>,
    /// The Offs a Looper key ends at once: still waiting on the tile it went down on.
    pub waiting_offs: WaitingOffs,
    pub model: BehaviorRenderModel,
}

pub struct NativeLayerEngine {
    behavior: NativeBehavior,
    state: NativeBehaviorState,
    interpretation_profile: InterpretationProfile,
    mapping_config: MappingConfig,
    tick: usize,
    random: LayerRandom,
    step_phase: StepPhase,
    /// The tiles under the scan bar at its last step, one per bar position.
    scan_bar: [bool; SCAN_BAR_LEN],
    /// The grid before the first input since the last step that changed tiles it did not play
    /// live, so the next step plays what they changed.
    unplayed_before: Option<GridSnapshot>,
    /// The steps the scan line stood still for and would have played.
    missed_by_line: usize,
    tile_notes: TileNotes,
    /// The page the last step played, of a behavior that has pages.
    page_played: Option<(usize, usize)>,
}

impl NativeLayerEngine {
    pub fn new(config: NativeLayerEngineConfig) -> Result<Self, String> {
        let mut random = LayerRandom::for_seed(config.random_seed);
        let behavior = config.behavior;
        let behavior_config = config.behavior_config.clone();
        let state = random.scope(|| behavior.init(behavior_config))?;
        let mut engine = Self::from_state(config, state)?;
        engine.random = random;
        Ok(engine)
    }

    pub fn from_serialized_state(
        config: NativeLayerEngineConfig,
        state: Value,
    ) -> Result<Self, String> {
        let mut random = LayerRandom::for_seed(config.random_seed);
        let state = random.scope(|| config.behavior.deserialize(state))?;
        let mut engine = Self::from_state(config, state)?;
        engine.random = random;
        Ok(engine)
    }

    fn from_state(
        config: NativeLayerEngineConfig,
        state: NativeBehaviorState,
    ) -> Result<Self, String> {
        Ok(Self {
            behavior: config.behavior,
            state,
            interpretation_profile: config.interpretation_profile,
            mapping_config: config.mapping_config,
            tick: 0,
            random: LayerRandom::for_seed(config.random_seed),
            step_phase: StepPhase::Stopped,
            scan_bar: [false; SCAN_BAR_LEN],
            unplayed_before: None,
            missed_by_line: 0,
            tile_notes: TileNotes::new(),
            page_played: None,
        })
    }

    pub fn serialized_state(&self) -> Result<Value, String> {
        self.behavior.serialize(&self.state)
    }

    pub fn capture_persistence_state(&self) -> (NativeBehavior, NativeBehaviorState) {
        (self.behavior, self.state.clone())
    }

    pub fn on_input(&mut self, input: DeviceInput) -> Result<BehaviorRenderModel, String> {
        Ok(self.on_input_result(input)?.model)
    }

    /// Runs `input` on the behavior. A press or release it plays live comes back as a live tile;
    /// with Note Preview on, a grid sequencer or generative world plays every press and release
    /// of the grid live. Every other change waits for the next step, which plays it on a layer
    /// that does not scan.
    pub fn on_input_result(&mut self, input: DeviceInput) -> Result<NativeInputResult, String> {
        let before = self.behavior.render_model(&self.state)?;
        let grid_tile = match input {
            DeviceInput::GridPress { x, y } => Some((x, y, true)),
            DeviceInput::GridRelease { x, y } => Some((x, y, false)),
            _ => None,
        };
        let mut context = BehaviorContext::new();
        context.step_phase = self.step_phase;
        let behavior = self.behavior;
        let state = self.state.clone();
        self.state = self
            .random
            .scope(|| behavior.on_input(state, input, &mut context))?;
        let after = self.behavior.render_model(&self.state)?;
        let previews = self.interpretation_profile.event.enabled
            && matches!(
                self.behavior.play_style(),
                PlayStyle::GridSequencer | PlayStyle::Generative
            );
        if let Some((x, y, down)) = grid_tile.filter(|_| previews) {
            context.play_tile(x, y, down);
        }
        let mut live_tiles = self.live_tile_intents(&context.live_tiles, &after);
        let waiting_offs = self.remember_unplayed(&before, &after, &mut live_tiles);
        Ok(NativeInputResult {
            live_tiles,
            waiting_offs,
            model: after,
        })
    }

    /// `intent` on the tile whose mapping it plays with: under Mapping Repeat its matching tile in
    /// the first scan section.
    pub fn with_mapping_tile(&self, mut intent: TileTriggerIntent) -> TileTriggerIntent {
        (intent.x, intent.y) = mapping_tile(
            GRID_WIDTH,
            GRID_HEIGHT,
            intent.x,
            intent.y,
            &self.interpretation_profile.state.tick,
        );
        intent
    }

    /// The index of the tile whose mapping tile `index` plays with.
    pub fn mapping_tile_index(&self, index: usize) -> usize {
        let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
        let strategy = &self.interpretation_profile.state.tick;
        let (x, y) = mapping_tile(GRID_WIDTH, GRID_HEIGHT, x, y, strategy);
        y * GRID_WIDTH + x
    }

    /// The tiles a behavior played live through `BehaviorContext::play_tile`, as intents at their
    /// intensity in `model`: a key down `Activate`, up `Deactivate`.
    fn live_tile_intents(
        &self,
        live_tiles: &[(usize, usize, bool)],
        model: &BehaviorRenderModel,
    ) -> Vec<TileTriggerIntent> {
        live_tiles
            .iter()
            .filter(|(x, y, _)| *x < GRID_WIDTH && *y < GRID_HEIGHT)
            .map(|&(x, y, down)| TileTriggerIntent {
                x,
                y,
                kind: if down {
                    TileTriggerKind::Activate
                } else {
                    TileTriggerKind::Deactivate
                },
                degree: compute_degree(GRID_WIDTH, GRID_HEIGHT, x, y, &self.interpretation_profile),
                intensity: model.tile_intensity(x, y),
            })
            .collect()
    }

    /// Keeps only the live tiles the tile-note count plays, on every layer, and what the step has
    /// still to play after an input led from `before` to `after` on a layer that does not scan;
    /// see `unplayed_presses::remember_unplayed`. On a Looper, whose keys hold their tiles as long
    /// as they are down, returns the Offs still waiting on tiles a live key went down on, which
    /// its key ends at once; a toggled tile keeps its Off waiting.
    fn remember_unplayed(
        &mut self,
        before: &BehaviorRenderModel,
        after: &BehaviorRenderModel,
        live_tiles: &mut Vec<TileTriggerIntent>,
    ) -> WaitingOffs {
        // A press at intensity 0 has played live even where the count keeps it from the
        // runtime, so no later step plays it again.
        let pressed = live_tiles.clone();
        let scans = self.interpretation_profile.scans();
        self.tile_notes.note_live(
            live_tiles,
            &self.mapping_config,
            &self.interpretation_profile,
        );
        if scans {
            return Vec::new();
        }
        let (unplayed, offs) = unplayed_presses::remember_unplayed(
            self.unplayed_before.take(),
            &to_snapshot(before),
            &to_snapshot(after),
            &pressed,
            self.tile_notes.struck(),
        );
        self.unplayed_before = unplayed;
        self.tile_notes.forget_dark(&after.tiles);
        if !self.behavior.strikes_each_press() {
            return Vec::new();
        }
        let mut offs = map_intents_to_musical_events(&offs, &self.mapping_config);
        self.tile_notes
            .note_played(&mut offs, &self.mapping_config, false);
        offs.events
            .into_iter()
            .zip(offs.event_intents.into_iter().map(Some))
            .collect()
    }

    pub fn tick(&mut self) -> Result<NativeTickResult, String> {
        self.tick_filtered(|_| true)
    }

    pub fn tick_filtered(
        &mut self,
        filter_intent: impl FnMut(&TileTriggerIntent) -> bool,
    ) -> Result<NativeTickResult, String> {
        self.tick_in(Some(BehaviorContext::new()), filter_intent)
    }

    /// A step whose world stands still: the scan line moves on over the tiles as they are, and
    /// without one only presses since the last step change any.
    pub fn tick_over_still_world(
        &mut self,
        filter_intent: impl FnMut(&TileTriggerIntent) -> bool,
    ) -> Result<NativeTickResult, String> {
        self.tick_in(None, filter_intent)
    }

    /// Steps the behavior in `context`, or without one leaves it as it is: what it plays live at
    /// the step comes back as live tiles, as an input's do.
    fn tick_in(
        &mut self,
        context: Option<BehaviorContext>,
        mut filter_intent: impl FnMut(&TileTriggerIntent) -> bool,
    ) -> Result<NativeTickResult, String> {
        let mut before = self.behavior.render_model(&self.state)?;
        let steps = context.is_some();
        let mut context = context.unwrap_or_default();
        if steps {
            let behavior = self.behavior;
            let state = self.state.clone();
            self.state = self
                .random
                .scope(|| behavior.on_tick(state, &mut context))?;
        } else {
            before.trigger_types = None;
        }
        let after = if steps {
            self.behavior.render_model(&self.state)?
        } else {
            before.clone()
        };

        let scanning = self.interpretation_profile.scans();
        // A new page's first lit column is a downbeat, not a Hold; the old page's Offs still go.
        let page = self.state.page_in_view();
        let page_turned = page != std::mem::replace(&mut self.page_played, page) && scanning;
        let stable = page_turned
            || (scanning || self.behavior.reports_stable_tiles())
                && self.mapping_config.stable.action != TriggerAction::None;
        let next = to_snapshot(&after);
        let intents = if scanning {
            let profile = &self.interpretation_profile;
            let intents = interpret_scan_step(&self.scan_bar, &next, self.tick, profile, stable);
            self.remember_scan_bar(&next);
            intents
        } else {
            let previous = to_snapshot(&before);
            let intents =
                interpret_grid_step(&previous, &next, &self.interpretation_profile, stable);
            match self.unplayed_before.take() {
                Some(unplayed) => unplayed_presses::fold_unplayed_presses(
                    &unplayed,
                    &previous,
                    &next,
                    &self.interpretation_profile,
                    stable,
                    self.behavior.strikes_each_press(),
                    intents,
                ),
                None => intents,
            }
        };
        // From here on a tile plays as the one whose mapping it has, at its own intensity.
        let intents = intents
            .into_iter()
            .map(|mut intent| {
                if page_turned && intent.kind == crate::TileTriggerKind::Stable {
                    intent.kind = crate::TileTriggerKind::Activate;
                }
                intent.intensity = after.tile_intensity(intent.x, intent.y);
                self.with_mapping_tile(intent)
            })
            .filter(|intent| filter_intent(intent))
            .collect::<Vec<_>>();
        let mut live_tiles = self.live_tile_intents(&context.live_tiles, &after);
        let mut mapped = map_intents_to_musical_events(&intents, &self.mapping_config);
        if scanning {
            self.tile_notes.forget_dark(&after.tiles);
            self.tile_notes
                .note_played(&mut mapped, &self.mapping_config, false);
        } else {
            self.tile_notes.note_strikes(&intents, &after.tiles);
            self.tile_notes
                .note_played(&mut mapped, &self.mapping_config, true);
        }
        self.tile_notes.note_unstamped_offs(&mapped.unstamped_offs);
        self.tile_notes.note_live(
            &mut live_tiles,
            &self.mapping_config,
            &self.interpretation_profile,
        );
        self.tick = self.tick.saturating_add(1);
        Ok(NativeTickResult {
            events: mapped.events,
            mapped_intents: mapped.intents,
            event_intents: mapped.event_intents.into_iter().map(Some).collect(),
            live_tiles,
            unstamped_offs: mapped.unstamped_offs,
            model: after,
        })
    }

    pub fn model(&self) -> Result<BehaviorRenderModel, String> {
        self.behavior.render_model(&self.state)
    }

    /// Counts the notes of a scan's step as its lanes play them: `events`, each with its intent.
    pub fn note_scanned_events(
        &mut self,
        events: &[MusicalEvent],
        intents: &[Option<TileTriggerIntent>],
    ) {
        self.tile_notes.note_scanned(events, intents);
    }

    pub fn set_mapping_config(&mut self, mapping_config: MappingConfig) {
        self.mapping_config = mapping_config;
    }

    /// A layer that scans strikes no tiles and plays presses with its bar, so it forgets the
    /// tiles its direct steps struck and the presses they had still to play, while it keeps
    /// counting the notes each tile has sounding; turning back from scan, which drains it, it
    /// counts none.
    pub fn set_interpretation_profile(&mut self, interpretation_profile: InterpretationProfile) {
        if interpretation_profile.scans() {
            self.tile_notes.forget_strikes();
            self.unplayed_before = None;
        } else if self.interpretation_profile.scans() {
            self.tile_notes.forget_notes();
        }
        self.interpretation_profile = interpretation_profile;
    }

    pub fn state(&self) -> &NativeBehaviorState {
        &self.state
    }

    pub fn behavior(&self) -> NativeBehavior {
        self.behavior
    }

    pub fn interpretation_profile(&self) -> &InterpretationProfile {
        &self.interpretation_profile
    }

    pub fn mapping_config(&self) -> &MappingConfig {
        &self.mapping_config
    }

    /// True for an overdubbing Looper, which records the keys played on its layer elsewhere.
    pub fn records_outside_notes(&self) -> bool {
        self.state.records_outside_tiles()
    }

    /// The lowest-index tile whose press this layer's mapping plays as `note`.
    pub fn tile_for_note(&self, note: u8) -> Option<usize> {
        activate_tile_for_note(&self.interpretation_profile, &self.mapping_config, note)
    }

    /// Where the transport is inside this layer's step for the inputs that follow.
    pub fn set_step_phase(&mut self, phase: StepPhase) {
        self.step_phase = phase;
    }

    /// See `NativeBehaviorState::set_setting`; the world keeps its place and sounding notes, and the
    /// next step plays the tiles another page changed.
    pub fn set_behavior_setting(&mut self, key: &str, value: &Value) -> bool {
        let paged = self.state.page_in_view().is_some();
        let before = paged.then(|| self.state.render_model());
        let state = &mut self.state;
        let set = self.random.scope(|| state.set_setting(key, value));
        if let Some(before) = before {
            let after = self.state.render_model();
            if after.tiles != before.tiles {
                self.remember_unplayed(&before, &after, &mut Vec::new());
            }
        }
        set
    }

    /// Records a press of `tile` at intensity `press`, or with None its release, played elsewhere,
    /// which already sounded, so the next step does not play it again. None when it records nothing; otherwise the Offs its press
    /// ends at once, of a tile whose Off still waits for the step, as after Clear Loop.
    pub fn record_outside_tile(
        &mut self,
        tile: usize,
        press: Option<u8>,
        phase: StepPhase,
    ) -> Result<Option<WaitingOffs>, String> {
        let before = self.behavior.render_model(&self.state)?;
        let recorded = self.state.record_outside_tile(tile, press, phase);
        let after = self.behavior.render_model(&self.state)?;
        let live_tile = (tile % GRID_WIDTH, tile / GRID_WIDTH, press.is_some());
        let mut live = self.live_tile_intents(&[live_tile], &after);
        let waiting_offs = self.remember_unplayed(&before, &after, &mut live);
        Ok(recorded.then_some(waiting_offs))
    }

    pub fn set_random_seed(&mut self, seed: RandomSeed) {
        if self.random.random_seed() != Some(seed) {
            self.random = LayerRandom::for_seed(Some(seed));
        }
    }
}

fn to_snapshot(model: &BehaviorRenderModel) -> GridSnapshot {
    GridSnapshot {
        width: GRID_WIDTH,
        height: GRID_HEIGHT,
        tiles: model.tiles.clone(),
        trigger_types: model.trigger_types.clone(),
    }
}

mod tile_notes;
mod transport_phase;
mod unplayed_presses;

#[cfg(test)]
mod tests;
