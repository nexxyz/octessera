//! A layer: its Build (`world`) and its Link (`layer_link`), which gets only the tiles Build gives
//! out (`layer_tiles`).

use crate::behavior::{BehaviorRenderModel, DeviceInput, StepPhase};
use crate::behavior_random::RandomSeed;
use crate::behaviors::{NativeBehavior, NativeBehaviorState};
use crate::grid::GRID_WIDTH;
use crate::interpretation::{InterpretationProfile, TileTriggerIntent};
use crate::layer_link::LayerLink;
use crate::layer_tiles::TileChange;
use crate::mapping::MappingConfig;
use crate::MusicalEvent;
use serde_json::Value;
use world::LayerWorld;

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
    /// The Offs a key ends at once: still waiting on the tile it went down on, of a behavior
    /// whose every press is a note of its own.
    pub waiting_offs: WaitingOffs,
    pub model: BehaviorRenderModel,
}

pub struct NativeLayerEngine {
    world: LayerWorld,
    link: LayerLink,
}

impl NativeLayerEngine {
    pub fn new(config: NativeLayerEngineConfig) -> Result<Self, String> {
        Ok(Self {
            world: LayerWorld::new(config.behavior, config.behavior_config, config.random_seed)?,
            link: LayerLink::new(config.interpretation_profile, config.mapping_config),
        })
    }

    pub fn from_serialized_state(
        config: NativeLayerEngineConfig,
        state: Value,
    ) -> Result<Self, String> {
        Ok(Self {
            world: LayerWorld::restored(config.behavior, state, config.random_seed)?,
            link: LayerLink::new(config.interpretation_profile, config.mapping_config),
        })
    }

    pub fn serialized_state(&self) -> Result<Value, String> {
        self.world.serialized_state()
    }

    pub fn capture_persistence_state(&self) -> (NativeBehavior, NativeBehaviorState) {
        (self.behavior(), self.state().clone())
    }

    pub fn tick(&mut self) -> Result<NativeTickResult, String> {
        self.tick_filtered(|_| true)
    }

    pub fn tick_filtered(
        &mut self,
        filter_intent: impl FnMut(&TileTriggerIntent) -> bool,
    ) -> Result<NativeTickResult, String> {
        let before = self.model()?;
        self.move_world()?;
        self.play_step(Some(before), filter_intent)
    }

    /// Steps the behavior, which plays nothing by itself.
    pub fn move_world(&mut self) -> Result<(), String> {
        self.world.step()
    }

    /// Plays the tiles as they are and moves nothing in the world: the scan line reads them, or
    /// without a line the changes since `moved_from` play, what the grid was before the behavior
    /// stepped. With none the world stood still, and only presses since the last step changed any.
    pub fn play_step(
        &mut self,
        moved_from: Option<BehaviorRenderModel>,
        filter_intent: impl FnMut(&TileTriggerIntent) -> bool,
    ) -> Result<NativeTickResult, String> {
        let now = self.world.standing_tiles(moved_from.is_some())?;
        let events = if self.link.scans() {
            Vec::new()
        } else {
            let heard = self.link.take_unplayed();
            if moved_from.is_none() {
                self.world.inputs_played(&now.tiles);
            }
            self.world
                .step_events(moved_from.as_ref(), &now, heard.as_deref())
        };
        Ok(self.link.play_step(now, events, filter_intent))
    }

    pub fn on_input(&mut self, input: DeviceInput) -> Result<BehaviorRenderModel, String> {
        Ok(self.on_input_result(input, None)?.model)
    }

    /// Runs `input` on the behavior. A press or release it plays live comes back as a live tile;
    /// with Note Preview on, so does every press and release of the grid on a behavior that does not
    /// play its presses itself, but for a press on a page that does not play. Every other change
    /// waits for the next step, which plays it on a layer that does not scan. `press_intensity` is
    /// how hard a press was played, None for a finger's; see `BehaviorContext`.
    pub fn on_input_result(
        &mut self,
        input: DeviceInput,
        press_intensity: Option<u8>,
    ) -> Result<NativeInputResult, String> {
        let input = self.world.input(input, press_intensity)?;
        Ok(self.link.play_input(input))
    }

    /// Records a press of `tile` at intensity `press`, or with None its release, played elsewhere,
    /// which already sounded, so the next step does not play it again. None when it records nothing;
    /// otherwise the Offs its press ends at once, of a tile whose Off still waits for the step, as
    /// after Clear Loop.
    pub fn record_outside_tile(
        &mut self,
        tile: usize,
        press: Option<u8>,
        phase: StepPhase,
    ) -> Result<Option<WaitingOffs>, String> {
        let (recorded, change) = self.world.record_outside_tile(tile, press, phase)?;
        let live = (tile % GRID_WIDTH, tile / GRID_WIDTH, press.is_some());
        let live_tiles = self.link.live_tile_intents(&[live], &change.after);
        let (_, waiting_offs) = self.link.play_change(&change, live_tiles);
        Ok(recorded.then_some(waiting_offs))
    }

    /// Whether the behavior records the keys played on its layer elsewhere now.
    pub fn records_outside_notes(&self) -> bool {
        self.state().records_outside_tiles()
    }

    /// See `NativeBehaviorState::set_setting`.
    pub fn set_behavior_setting(&mut self, key: &str, value: &Value) -> bool {
        let (set, change) = self.world.set_setting(key, value);
        self.play_page_change(change);
        set
    }

    /// Plays page `page`, which the player picked, from the next step on; see `BehaviorWorld`.
    pub fn turn_page(&mut self, page: (usize, usize)) {
        let change = self.world.turn_page(page);
        self.play_page_change(change);
    }

    /// Turns to the page due where `start_world_at` put the behavior.
    pub fn play_page_due(&mut self) {
        let change = self.world.play_page_due();
        self.play_page_change(change);
    }

    fn play_page_change(&mut self, change: Option<TileChange>) {
        if let Some(change) = change {
            self.link.play_change(&change, Vec::new());
        }
    }

    pub fn behavior(&self) -> NativeBehavior {
        self.world.behavior()
    }

    pub fn state(&self) -> &NativeBehaviorState {
        self.world.state()
    }

    /// The tiles the layer plays.
    pub fn model(&self) -> Result<BehaviorRenderModel, String> {
        self.world.model()
    }

    /// What the grid shows: the page seen, where the behavior has pages.
    pub fn seen_model(&self) -> BehaviorRenderModel {
        self.state().seen_model()
    }

    /// Where the transport is inside this layer's step for the inputs that follow.
    pub fn set_step_phase(&mut self, phase: StepPhase) {
        self.world.set_step_phase(phase);
    }

    pub fn set_random_seed(&mut self, seed: RandomSeed) {
        self.world.set_random_seed(seed);
    }

    pub fn restart_random(&mut self) {
        self.world.restart_random();
    }

    /// Forgets the presses kept for the next step, as Stop does; see `BehaviorWorld`.
    pub fn forget_presses_ahead(&mut self) {
        self.world.forget_presses_ahead();
    }

    /// Tells the behavior that it stands still from here; see `BehaviorWorld`.
    pub fn pause_world(&mut self) {
        self.world.pause();
    }

    /// Ends the recording of the presses still down; see `BehaviorWorld`.
    pub fn end_recorded_presses(&mut self, phase: StepPhase) {
        self.world.end_recorded_presses(phase);
    }

    /// Puts the behavior at its first step, under a scan line that goes on.
    pub fn start_world_over(&mut self) {
        self.world.start_over();
    }

    /// Puts what the behavior counts at its step `step`, as if it had run up to there. The tiles stay
    /// until the step to come.
    pub fn start_world_at(&mut self, step: usize) {
        self.world.start_at(step);
    }

    /// Whether the behavior plays its step `step` next, within the cycle it counts.
    pub fn world_stands_at(&self, step: usize) -> bool {
        self.world.stands_at(step)
    }

    pub fn reset_transport_phase(&mut self) {
        self.world.inputs_dropped();
        self.link.start_over();
        self.world.start_over();
    }

    /// Goes on where `replaced`, the engine this one starts over from, stood.
    pub fn take_place(&mut self, replaced: Self) {
        self.world.take_place(replaced.world);
        self.link.take_place(replaced.link);
    }

    pub fn interpretation_profile(&self) -> &InterpretationProfile {
        self.link.interpretation_profile()
    }

    pub fn set_interpretation_profile(&mut self, interpretation_profile: InterpretationProfile) {
        if self.link.scans() != interpretation_profile.scans() {
            self.world.inputs_dropped();
        }
        self.link.set_interpretation_profile(interpretation_profile);
    }

    pub fn mapping_config(&self) -> &MappingConfig {
        self.link.mapping_config()
    }

    pub fn set_mapping_config(&mut self, mapping_config: MappingConfig) {
        self.link.set_mapping_config(mapping_config);
    }

    /// `intent` on the tile whose mapping it plays with: under Mapping Repeat its matching tile in
    /// the first scan section.
    pub fn with_mapping_tile(&self, intent: TileTriggerIntent) -> TileTriggerIntent {
        self.link.with_mapping_tile(intent)
    }

    /// The index of the tile whose mapping tile `index` plays with.
    pub fn mapping_tile_index(&self, index: usize) -> usize {
        self.link.mapping_tile_index(index)
    }

    /// The lowest-index tile whose press this layer's mapping plays as `note`.
    pub fn tile_for_note(&self, note: u8) -> Option<usize> {
        self.link.tile_for_note(note)
    }

    /// Counts the notes of a scan's step as its lanes play them: `events`, each with its intent.
    pub fn note_scanned_events(
        &mut self,
        events: &[MusicalEvent],
        intents: &[Option<TileTriggerIntent>],
    ) {
        self.link.note_scanned_events(events, intents);
    }

    /// Whether inputs changed tiles that wait for the next step to play them.
    pub fn has_unplayed_presses(&self) -> bool {
        self.link.has_unplayed_presses()
    }

    /// Forgets what the scan line saw, so its next step compares with dark tiles, and the notes
    /// the layer's steps had sounding, which the drain that calls this ended.
    pub fn forget_drained_notes(&mut self) {
        self.link.forget_drained_notes();
    }

    /// The tiles under the scan line as the grid shows them: none while it shows a page that does not
    /// play.
    pub fn shown_scan_line(&self) -> impl Iterator<Item = usize> {
        let shown = self.world.plays_the_page_seen();
        self.playing_scan_line().filter(move |_| shown)
    }

    /// The tiles under the scan line at the step that sounded last, before the first step those it
    /// plays first; none when the layer does not scan.
    pub fn playing_scan_line(&self) -> impl Iterator<Item = usize> {
        self.link.playing_scan_line().into_iter()
    }

    /// The scan line, which ran as `before` until now, goes on as `after`, in another direction, from
    /// where it is: where that turns it round it reads the line it is on again, as at a ping-pong's
    /// ends.
    pub fn turn_scan_line_round(
        &mut self,
        before: &crate::TickStrategy,
        after: &crate::TickStrategy,
    ) {
        self.link.turn_scan_line_round(before, after);
    }

    pub fn interpretation_tick(&self) -> usize {
        self.link.tick()
    }

    /// Lets the scan line play its step `tick` next.
    pub fn start_line_at(&mut self, tick: usize) {
        self.link.start_line_at(tick);
    }

    /// Whether the scan line plays its step `step` next, within its pass.
    pub fn line_stands_at(&self, step: usize) -> bool {
        self.link.line_stands_at(step)
    }
}

mod world;

#[cfg(test)]
mod tests;
