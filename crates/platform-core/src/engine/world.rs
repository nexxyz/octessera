//! A layer's Build: the behavior, its world and random stream, and everything that moves or changes
//! them. It gives out tiles and knows nothing of how they are played.

use crate::behavior::{BehaviorContext, BehaviorRenderModel, DeviceInput, StepPhase};
use crate::behavior_random::{LayerRandom, RandomSeed};
use crate::behaviors::{step_events, LitTile, NativeBehavior, NativeBehaviorState};
use crate::layer_tiles::{InputTiles, TileChange, TileEvent};
use crate::step_cycle::same_step;
use serde_json::Value;

pub(super) struct LayerWorld {
    behavior: NativeBehavior,
    state: NativeBehaviorState,
    random: LayerRandom,
    step_phase: StepPhase,
}

impl LayerWorld {
    pub(super) fn new(
        behavior: NativeBehavior,
        config: Value,
        seed: Option<RandomSeed>,
    ) -> Result<Self, String> {
        Self::built(behavior, seed, || behavior.init(config))
    }

    pub(super) fn restored(
        behavior: NativeBehavior,
        state: Value,
        seed: Option<RandomSeed>,
    ) -> Result<Self, String> {
        Self::built(behavior, seed, || behavior.deserialize(state))
    }

    fn built(
        behavior: NativeBehavior,
        seed: Option<RandomSeed>,
        build: impl FnOnce() -> Result<NativeBehaviorState, String>,
    ) -> Result<Self, String> {
        let mut random = LayerRandom::for_seed(seed);
        let state = random.scope(build)?;
        Ok(Self {
            behavior,
            state,
            random,
            step_phase: StepPhase::Stopped,
        })
    }

    pub(super) fn serialized_state(&self) -> Result<Value, String> {
        self.behavior.serialize(&self.state)
    }

    pub(super) fn behavior(&self) -> NativeBehavior {
        self.behavior
    }

    pub(super) fn state(&self) -> &NativeBehaviorState {
        &self.state
    }

    pub(super) fn model(&self) -> Result<BehaviorRenderModel, String> {
        self.behavior.render_model(&self.state)
    }

    /// The tiles as they are, which say nothing of their own when the world has not `moved`.
    pub(super) fn standing_tiles(&self, moved: bool) -> Result<BehaviorRenderModel, String> {
        let mut model = self.model()?;
        if !moved {
            model.trigger_types = None;
        }
        Ok(model)
    }

    /// What the behavior says of the step that led to the tiles `now`; see `step_events`.
    pub(super) fn step_events(
        &self,
        moved_from: Option<&BehaviorRenderModel>,
        now: &BehaviorRenderModel,
        heard: Option<&[bool]>,
    ) -> Vec<TileEvent> {
        let before = moved_from.unwrap_or(now);
        step_events(&before.tiles, now, heard, self.behavior.lit_tile())
    }

    /// The layer played what inputs changed up to the tiles `lit` now; see `BehaviorWorld`.
    pub(super) fn inputs_played(&mut self, lit: &[bool]) {
        self.state.settle_inputs(lit, true);
    }

    /// The layer dropped what inputs changed since the last step; see `BehaviorWorld`.
    pub(super) fn inputs_dropped(&mut self) {
        let now = self.state.render_model();
        self.state.settle_inputs(&now.tiles, false);
    }

    /// Steps the behavior, which plays nothing by itself.
    pub(super) fn step(&mut self) -> Result<(), String> {
        let behavior = self.behavior;
        let state = self.state.clone();
        self.state = self
            .random
            .scope(|| behavior.on_tick(state, &mut BehaviorContext::new()))?;
        Ok(())
    }

    pub(super) fn input(
        &mut self,
        input: DeviceInput,
        press_intensity: Option<u8>,
    ) -> Result<InputTiles, String> {
        let before = self.model()?;
        let grid_tile = match input {
            DeviceInput::GridPress { x, y } => Some((x, y, true)),
            DeviceInput::GridRelease { x, y } => Some((x, y, false)),
            _ => None,
        };
        let mut context = BehaviorContext::new();
        context.step_phase = self.step_phase;
        context.press_intensity = press_intensity;
        let behavior = self.behavior;
        let state = self.state.clone();
        self.state = self
            .random
            .scope(|| behavior.on_input(state, input, &mut context))?;
        let after = self.model()?;
        let seen_plays = self.plays_the_page_seen();
        Ok(InputTiles {
            change: self.change(before, after),
            live: context.live_tiles,
            left_unplayed: grid_tile.filter(|(_, _, down)| {
                !behavior.play_style().plays_its_presses() && (seen_plays || !down)
            }),
            press_intensity,
        })
    }

    /// Whether it recorded the press or release, and what that did to the tiles.
    pub(super) fn record_outside_tile(
        &mut self,
        tile: usize,
        press: Option<u8>,
        phase: StepPhase,
    ) -> Result<(bool, TileChange), String> {
        let before = self.model()?;
        let recorded = self.state.record_outside_tile(tile, press, phase);
        let after = self.model()?;
        Ok((recorded, self.change(before, after)))
    }

    /// See `NativeBehaviorState::set_setting`. Also returns what another page changed.
    pub(super) fn set_setting(&mut self, key: &str, value: &Value) -> (bool, Option<TileChange>) {
        self.set(|state| state.set_setting(key, value))
    }

    pub(super) fn turn_page(&mut self, page: (usize, usize)) -> Option<TileChange> {
        self.set(|state| state.turn_page(page)).1
    }

    pub(super) fn play_page_due(&mut self) -> Option<TileChange> {
        self.set(NativeBehaviorState::play_page_due).1
    }

    fn set<T>(
        &mut self,
        set: impl FnOnce(&mut NativeBehaviorState) -> T,
    ) -> (T, Option<TileChange>) {
        let paged = self.state.pages().is_some();
        let before = paged.then(|| self.state.render_model());
        let state = &mut self.state;
        let result = self.random.scope(|| set(state));
        let change = before.and_then(|before| {
            let after = self.state.render_model();
            (after.tiles != before.tiles).then(|| self.change(before, after))
        });
        (result, change)
    }

    fn change(&self, before: BehaviorRenderModel, after: BehaviorRenderModel) -> TileChange {
        TileChange {
            before,
            after,
            press_ends_note: self.behavior.lit_tile() == LitTile::StruckAgain,
        }
    }

    /// Whether the grid shows what the layer plays, not a page Prepare holds.
    pub(super) fn plays_the_page_seen(&self) -> bool {
        let pages = self.state.pages();
        pages.is_none_or(|pages| pages.seen() == pages.playing)
    }

    pub(super) fn set_step_phase(&mut self, phase: StepPhase) {
        self.step_phase = phase;
    }

    pub(super) fn set_random_seed(&mut self, seed: RandomSeed) {
        if self.random.random_seed() != Some(seed) {
            self.random = LayerRandom::for_seed(Some(seed));
        }
    }

    pub(super) fn restart_random(&mut self) {
        self.random.restart();
    }

    pub(super) fn forget_presses_ahead(&mut self) {
        self.state.forget_presses_ahead();
    }

    pub(super) fn pause(&mut self) {
        self.state.pause();
    }

    pub(super) fn end_recorded_presses(&mut self, phase: StepPhase) {
        self.state.end_recorded_presses(phase);
    }

    pub(super) fn start_over(&mut self) {
        let state = &mut self.state;
        self.random.scope(|| state.reset_transport_phase());
    }

    pub(super) fn start_at(&mut self, step: usize) {
        self.state.stand_at(step);
    }

    pub(super) fn stands_at(&self, step: usize) -> bool {
        let counted = self.state.step_in_cycle();
        counted.is_none_or(|(at, cycle)| same_step(at, step, cycle))
    }

    /// Goes on where `replaced` stood, with what the player drew or recorded on it and the presses
    /// still down.
    pub(super) fn take_place(&mut self, replaced: Self) {
        if let Some((step, _)) = replaced.state.step_in_cycle() {
            self.state.stand_at(step);
        }
        self.state.keep_handmade(replaced.state);
    }
}
