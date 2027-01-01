//! A layer's Build: the behavior, its world and random stream, and everything that moves or changes
//! them. It gives out tiles and knows nothing of how they are played.

use crate::behavior::{BehaviorContext, BehaviorRenderModel, DeviceInput, HeardForm, StepPhase};
use crate::behavior_random::{LayerRandom, RandomSeed};
use crate::behaviors::{step_events, NativeBehavior, NativeBehaviorState};
use crate::layer_tiles::{InputTiles, StepTiles, TileChange, TilePress};
use crate::step_cycle::same_step;
use crate::GRID_WIDTH;
use serde_json::Value;

pub(super) struct LayerWorld {
    behavior: NativeBehavior,
    state: NativeBehaviorState,
    random: LayerRandom,
    step_phase: StepPhase,
    heard: [u8; GRID_WIDTH],
    /// See `BehaviorContext::before_inputs`.
    before_inputs: Option<Vec<bool>>,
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
            heard: behavior.hears().map_or([0; GRID_WIDTH], HeardForm::silence),
            before_inputs: None,
        })
    }

    pub(super) fn serialized_state(&self) -> Result<Value, String> {
        self.state.serialize()
    }

    pub(super) fn behavior(&self) -> NativeBehavior {
        self.behavior
    }

    pub(super) fn state(&self) -> &NativeBehaviorState {
        &self.state
    }

    pub(super) fn model(&self) -> BehaviorRenderModel {
        self.state.render_model()
    }

    /// What the behavior says of the step that led from the tiles `before` to `now`.
    pub(super) fn step_tiles(
        &self,
        before: BehaviorRenderModel,
        now: &BehaviorRenderModel,
    ) -> StepTiles {
        let lit_tile = self.behavior.lit_tile();
        StepTiles {
            events: step_events(&before.tiles, now, lit_tile),
            before: before.tiles,
            lit_tile,
        }
    }

    /// Steps the behavior, which plays nothing by itself.
    pub(super) fn step(&mut self) {
        let state = self.state.clone();
        let mut context = BehaviorContext::new();
        context.heard = self.heard;
        context.before_inputs = self.before_inputs.take();
        self.state = self.random.scope(|| state.on_tick(&mut context));
    }

    pub(super) fn input(&mut self, input: DeviceInput, press_intensity: Option<u8>) -> InputTiles {
        let before = self.model();
        self.before_inputs
            .get_or_insert_with(|| before.tiles.clone());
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
        self.state = self.random.scope(|| state.on_input(input, &mut context));
        let after = self.model();
        let seen_plays = self.plays_the_page_seen();
        let live_tile = |(x, y, down)| TilePress {
            x,
            y,
            down,
            intensity: after.tile_intensity(x, y),
        };
        InputTiles {
            live: context.live_tiles.into_iter().map(live_tile).collect(),
            previewed: grid_tile
                .filter(|(_, _, down)| behavior.previews_presses() && (seen_plays || !down))
                .map(live_tile)
                .map(|tile| TilePress {
                    intensity: press_intensity.unwrap_or(tile.intensity),
                    ..tile
                }),
            ended: context
                .ended_tiles
                .into_iter()
                .map(|(x, y)| live_tile((x, y, false)))
                .collect(),
            change: TileChange { before, after },
        }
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
            (after.tiles != before.tiles).then_some(TileChange { before, after })
        });
        (result, change)
    }

    /// Whether the grid shows what the layer plays, not a page Prepare holds.
    pub(super) fn plays_the_page_seen(&self) -> bool {
        let pages = self.state.pages();
        pages.is_none_or(|pages| pages.seen() == pages.playing)
    }

    pub(super) fn set_step_phase(&mut self, phase: StepPhase) {
        self.step_phase = phase;
    }

    pub(super) fn set_heard(&mut self, heard: [u8; GRID_WIDTH]) {
        self.heard = heard;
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

    /// What inputs changed since the last step is nothing for the next one to say.
    /// A tile dark here that an input lights again before that step still counts as on for a behavior
    /// that had struck it (`PlayedTiles`), so its next strike is not said.
    pub(super) fn forget_inputs(&mut self) {
        self.before_inputs = None;
    }

    pub(super) fn start_over(&mut self) {
        self.forget_inputs();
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
