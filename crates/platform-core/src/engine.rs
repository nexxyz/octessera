use crate::behavior::{BehaviorContext, BehaviorRenderModel, DeviceInput, StepPhase};
use crate::behavior_random::{LayerRandom, RandomSeed};
use crate::behaviors::{NativeBehavior, NativeBehaviorState};
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::{
    interpret_grid_step, interpret_scan_step, GridSnapshot, InterpretationProfile,
    TileTriggerIntent,
};
use crate::interpretation_scan::{compute_degree, scan_line};
use crate::mapping::{
    activate_tile_for_note, map_intents_to_musical_events, MappingConfig, MappingResult,
    TriggerAction,
};
use crate::transforms::{apply_global_sound, GlobalSoundConfig};
use crate::MusicalEvent;
use crate::{PlayStyle, TileTriggerKind};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct NativeLayerEngineConfig {
    pub behavior: NativeBehavior,
    pub behavior_config: Value,
    pub interpretation_profile: InterpretationProfile,
    pub mapping_config: MappingConfig,
    pub global_sound: GlobalSoundConfig,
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
    /// The tiles the input pressed live, for runtime modulation.
    pub mapped_intents: Vec<TileTriggerIntent>,
    /// The tiles the input plays at once: `Activate` a key going down, `Deactivate` its key-up.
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
    global_sound: GlobalSoundConfig,
    tick: usize,
    random: LayerRandom,
    step_phase: StepPhase,
    /// The tiles under the scan bar at its last step, one per bar position.
    scan_bar: [bool; SCAN_BAR_LEN],
    /// The grid before the first input since the last step that changed tiles it did not play
    /// live, so the next step plays what the inputs changed.
    unplayed_before: Option<GridSnapshot>,
    /// The lit tiles a step struck, whose Off a live key-up does not cover.
    struck_tiles: [bool; TILE_COUNT],
    /// Per tile, the Ons and Stables a direct step or a live key played that no Off has ended
    /// yet. A step plays no Off for a tile with none.
    sounding_tiles: [u8; TILE_COUNT],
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
            global_sound: config.global_sound,
            tick: 0,
            random: LayerRandom::for_seed(config.random_seed),
            step_phase: StepPhase::Stopped,
            scan_bar: [false; SCAN_BAR_LEN],
            unplayed_before: None,
            struck_tiles: [false; TILE_COUNT],
            sounding_tiles: [0; TILE_COUNT],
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
        let live_tiles = self.live_tile_intents(&context.live_tiles);
        let waiting_offs = self.remember_unplayed(&before, &after, &live_tiles)?;
        let mapped_intents = live_tiles
            .iter()
            .filter(|intent| intent.kind == TileTriggerKind::Activate)
            .cloned()
            .collect();
        Ok(NativeInputResult {
            mapped_intents,
            live_tiles,
            waiting_offs,
            model: after,
        })
    }

    /// The tiles a behavior played live through `BehaviorContext::play_tile`, as intents: a key
    /// down `Activate`, up `Deactivate`.
    fn live_tile_intents(&self, live_tiles: &[(usize, usize, bool)]) -> Vec<TileTriggerIntent> {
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
            })
            .collect()
    }

    /// Keeps what the step has still to play after an input led from `before` to `after` on a
    /// layer that does not scan; see `unplayed_presses::remember_unplayed`. On a Looper, whose
    /// keys hold their tiles as long as they are down, returns the Offs still waiting on tiles a
    /// live key went down on, which its key ends at once; a toggled tile keeps its Off waiting.
    fn remember_unplayed(
        &mut self,
        before: &BehaviorRenderModel,
        after: &BehaviorRenderModel,
        live_tiles: &[TileTriggerIntent],
    ) -> Result<WaitingOffs, String> {
        if self.interpretation_profile.scans() {
            return Ok(Vec::new());
        }
        note_sounding(&mut self.sounding_tiles, live_tiles);
        let (unplayed, offs) = unplayed_presses::remember_unplayed(
            self.unplayed_before.take(),
            &to_snapshot(before),
            &to_snapshot(after),
            live_tiles,
            &self.struck_tiles,
        );
        self.unplayed_before = unplayed;
        forget_dark_tiles(&mut self.struck_tiles, &after.tiles);
        if self.behavior != NativeBehavior::Looper {
            return Ok(Vec::new());
        }
        note_sounding(&mut self.sounding_tiles, &offs);
        let offs = map_intents_to_musical_events(&offs, &self.mapping_config);
        let (events, event_intents) = self.finalize_events(&offs)?;
        Ok(events.into_iter().zip(event_intents).collect())
    }

    pub fn tick(&mut self) -> Result<NativeTickResult, String> {
        self.tick_filtered(|_| true)
    }

    pub fn tick_filtered(
        &mut self,
        filter_intent: impl FnMut(&TileTriggerIntent) -> bool,
    ) -> Result<NativeTickResult, String> {
        self.tick_in(BehaviorContext::new(), filter_intent)
    }

    /// Steps the behavior in `context`: what it plays live at the step comes back as live tiles,
    /// as an input's do.
    fn tick_in(
        &mut self,
        mut context: BehaviorContext,
        mut filter_intent: impl FnMut(&TileTriggerIntent) -> bool,
    ) -> Result<NativeTickResult, String> {
        let before = self.behavior.render_model(&self.state)?;
        let page_before = self.state.page_in_view();
        let behavior = self.behavior;
        let state = self.state.clone();
        self.state = self
            .random
            .scope(|| behavior.on_tick(state, &mut context))?;
        let after = self.behavior.render_model(&self.state)?;

        let scanning = self.interpretation_profile.scans();
        // A new page's first lit column is a downbeat, not a Hold; the old page's Offs still go.
        let page_turned = scanning && self.state.page_in_view() != page_before;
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
                    intents,
                ),
                None => intents,
            }
        };
        let intents = intents
            .into_iter()
            .map(|mut intent| {
                if page_turned && intent.kind == crate::TileTriggerKind::Stable {
                    intent.kind = crate::TileTriggerKind::Activate;
                }
                intent
            })
            .filter(|intent| filter_intent(intent))
            .filter(|intent| {
                scanning
                    || intent.kind != TileTriggerKind::Deactivate
                    || self.sounding_tiles[intent.y * GRID_WIDTH + intent.x] > 0
            })
            .collect::<Vec<_>>();
        for intent in intents
            .iter()
            .filter(|intent| !scanning && intent.kind == TileTriggerKind::Activate)
        {
            self.struck_tiles[intent.y * GRID_WIDTH + intent.x] = true;
        }
        forget_dark_tiles(&mut self.struck_tiles, &after.tiles);
        let live_tiles = self.live_tile_intents(&context.live_tiles);
        if !scanning {
            note_sounding(&mut self.sounding_tiles, &intents);
            note_sounding(&mut self.sounding_tiles, &live_tiles);
        }
        self.tick = self.tick.saturating_add(1);
        let mapped = map_intents_to_musical_events(&intents, &self.mapping_config);
        let (events, event_intents) = self.finalize_events(&mapped)?;

        Ok(NativeTickResult {
            events,
            mapped_intents: mapped.intents,
            event_intents,
            live_tiles,
            unstamped_offs: mapped.unstamped_offs,
            model: after,
        })
    }

    pub fn model(&self) -> Result<BehaviorRenderModel, String> {
        self.behavior.render_model(&self.state)
    }

    pub fn set_mapping_config(&mut self, mapping_config: MappingConfig) {
        self.mapping_config = mapping_config;
    }

    /// A layer that scans strikes no tiles and plays presses with its bar, so it forgets the
    /// tiles its direct steps struck and the presses they had still to play.
    pub fn set_interpretation_profile(&mut self, interpretation_profile: InterpretationProfile) {
        if interpretation_profile.scans() {
            self.struck_tiles = [false; TILE_COUNT];
            self.sounding_tiles = [u8::MAX; TILE_COUNT];
            self.unplayed_before = None;
        }
        self.interpretation_profile = interpretation_profile;
    }

    /// Stores the tiles under the bar at this step, position by position, for the next step to
    /// compare with, whichever section or way the bar moves next.
    fn remember_scan_bar(&mut self, next: &GridSnapshot) {
        let strategy = &self.interpretation_profile.state.tick;
        let line = scan_line(next.width, next.height, self.tick, strategy);
        for (seen, tile) in self.scan_bar.iter_mut().zip(line) {
            *seen = next.tiles.get(tile).copied().unwrap_or(false);
        }
    }

    pub fn set_global_sound(&mut self, global_sound: GlobalSoundConfig) {
        self.global_sound = global_sound;
    }

    /// The tiles under the scan bar at the step that sounded last, before the first step those it
    /// plays first; none when the layer does not scan.
    pub fn shown_scan_line(&self) -> impl Iterator<Item = usize> {
        let tiles = if self.interpretation_profile.scans() {
            scan_line(
                GRID_WIDTH,
                GRID_HEIGHT,
                self.tick.saturating_sub(1),
                &self.interpretation_profile.state.tick,
            )
        } else {
            Vec::new()
        };
        tiles.into_iter()
    }

    /// Keeps the scan line where `before`, the scan it ran until now, left it when it starts
    /// running the other way.
    pub fn turn_scan_line_round(&mut self, before: &crate::TickStrategy) {
        self.tick = crate::interpretation_scan::turned_round_tick(
            GRID_WIDTH,
            GRID_HEIGHT,
            self.tick,
            before,
        );
    }

    /// Whether inputs changed tiles that wait for the next step to play them.
    pub fn has_unplayed_presses(&self) -> bool {
        self.unplayed_before.is_some()
    }

    /// Forgets what the scan bar saw, so its next step compares with dark tiles.
    pub fn forget_scanned_line(&mut self) {
        self.scan_bar = [false; SCAN_BAR_LEN];
    }

    pub fn reset_transport_phase(&mut self) {
        self.tick = 0;
        self.scan_bar = [false; SCAN_BAR_LEN];
        self.unplayed_before = None;
        self.struck_tiles = [false; TILE_COUNT];
        let state = &mut self.state;
        self.random.scope(|| state.reset_transport_phase());
    }

    pub fn set_random_seed(&mut self, seed: RandomSeed) {
        if self.random.random_seed() != Some(seed) {
            self.random = LayerRandom::for_seed(Some(seed));
        }
    }

    pub fn restart_random(&mut self) {
        self.random.restart();
    }

    pub fn interpretation_tick(&self) -> usize {
        self.tick
    }

    pub fn set_interpretation_tick(&mut self, tick: usize) {
        self.tick = tick;
    }

    /// Counts one step without ticking the behavior.
    pub fn advance_interpretation_tick(&mut self) {
        self.tick = self.tick.saturating_add(1);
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

    /// See `NativeBehaviorState::set_setting`; the world keeps its place and sounding notes.
    pub fn set_behavior_setting(&mut self, key: &str, value: &Value) -> bool {
        let state = &mut self.state;
        self.random.scope(|| state.set_setting(key, value))
    }

    /// Records a press or release of `tile` played elsewhere, which already sounded, so the next
    /// step does not play it again. None when it records nothing; otherwise the Offs its press
    /// ends at once, of a tile whose Off still waits for the step, as after Clear Loop.
    pub fn record_outside_tile(
        &mut self,
        tile: usize,
        pressed: bool,
        phase: StepPhase,
    ) -> Result<Option<WaitingOffs>, String> {
        let before = self.behavior.render_model(&self.state)?;
        let recorded = self.state.record_outside_tile(tile, pressed, phase);
        let after = self.behavior.render_model(&self.state)?;
        let live = self.live_tile_intents(&[(tile % GRID_WIDTH, tile / GRID_WIDTH, pressed)]);
        let waiting_offs = self.remember_unplayed(&before, &after, &live)?;
        Ok(recorded.then_some(waiting_offs))
    }

    fn finalize_events(
        &mut self,
        mapped: &MappingResult,
    ) -> Result<(Vec<MusicalEvent>, Vec<Option<TileTriggerIntent>>), String> {
        let event_intents: Vec<_> = mapped.event_intents.iter().cloned().map(Some).collect();
        let events = apply_global_sound(&mapped.events, &self.global_sound);
        if events.len() != event_intents.len() {
            return Err("event intent metadata length mismatch after global sound".into());
        }
        Ok((events, event_intents))
    }
}

/// The longest scan bar: a whole column or row.
const SCAN_BAR_LEN: usize = if GRID_WIDTH > GRID_HEIGHT {
    GRID_WIDTH
} else {
    GRID_HEIGHT
};

const TILE_COUNT: usize = GRID_WIDTH * GRID_HEIGHT;

fn note_sounding(sounding: &mut [u8; TILE_COUNT], intents: &[TileTriggerIntent]) {
    for intent in intents {
        let count = &mut sounding[intent.y * GRID_WIDTH + intent.x];
        *count = match intent.kind {
            TileTriggerKind::Activate | TileTriggerKind::Stable => count.saturating_add(1),
            TileTriggerKind::Deactivate => count.saturating_sub(1),
        };
    }
}

fn forget_dark_tiles(struck: &mut [bool; TILE_COUNT], tiles: &[bool]) {
    for (index, struck) in struck.iter_mut().enumerate() {
        *struck &= tiles.get(index) == Some(&true);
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

mod unplayed_presses;

#[cfg(test)]
mod tests;
