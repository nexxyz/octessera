use super::native_impl::state_codec;
use super::{KeptAtRestart, Pages};
use crate::behavior::{
    ActionAnswer, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput, StepPhase,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

/// Whether a world that spawns on step `step` of every `interval` steps does so on step `tick` of
/// its count; never while `interval` is 0.
pub(crate) fn interval_due(tick: usize, interval: usize, step: usize) -> bool {
    interval > 0 && tick % interval == step % interval
}

/// The rules of one behavior's world: how its state is built, saved, restored, stepped, touched,
/// drawn and offered as settings. A behavior registers its state type in `native_behavior.rs`.
pub(crate) trait BehaviorWorld: Sized + Serialize + DeserializeOwned {
    fn init(config: Value) -> Result<Self, String>;

    /// A saved state read field by field through `state_codec`, so one unreadable field loads at
    /// its default instead of refusing the whole patch.
    fn restore(data: Value) -> Result<Self, String>;

    fn save(state: &Self) -> Result<Value, String> {
        state_codec::serialize(state)
    }

    fn on_input(state: Self, input: DeviceInput, context: &mut BehaviorContext) -> Self;

    fn on_tick(state: Self, context: &mut BehaviorContext) -> Self;

    /// The tiles the layer plays, which the grid shows too unless `seen_model` says otherwise.
    fn render_model(state: &Self) -> BehaviorRenderModel;

    /// The pages of a world that plays one page of a larger canvas; None for every other. It lists
    /// the settings `PAGE_X`, `PAGE_Y` and `PREPARE`; the first two turn only the page Prepare shows,
    /// and the page that plays is picked with `turn_page`.
    fn pages(_state: &Self) -> Option<Pages> {
        None
    }

    /// Plays page `page` from the step to come on, as the player picked it: a turn the behavior has
    /// due on that step does not come on top.
    fn turn_page(_state: &mut Self, _page: (usize, usize)) {}

    /// What the grid shows while the page seen is not the one that plays.
    fn seen_model(state: &Self) -> BehaviorRenderModel {
        Self::render_model(state)
    }

    /// The behavior's settings rows. An empty list means the behavior has no Settings entry at
    /// all, so a behavior whose actions turn saved settings (`action_setting_keys`) must list rows.
    fn config_menu() -> Vec<BehaviorConfigItem> {
        Vec::new()
    }

    /// What the behavior says of its action `action_type`, which left it in `state`; None for an
    /// action that needs no toast of its own.
    fn action_answer(_state: &Self, _action_type: &str) -> Option<ActionAnswer> {
        None
    }

    /// Empties the grid and keeps the settings; the next step ends the notes of the tiles that
    /// were lit. Runs for a behavior that lists `clear_grid_item` among its settings rows.
    fn clear_grid(_state: &mut Self) {}

    /// Restarts whatever the behavior counts in steps, on a transport restart.
    fn reset_transport_phase(state: &mut Self) {
        Self::stand_at(state, 0);
    }

    /// The step the behavior plays next in the cycle it counts its layer's steps through, and that
    /// cycle's length, 0 while the count changes nothing; None for a world that counts none. A world
    /// that spawns by an Interval counts through it, and draws nothing from the count, which a
    /// restart in time puts at another step.
    fn step_in_cycle(_state: &Self) -> Option<(usize, usize)> {
        None
    }

    /// Lets the behavior play step `step` next, as on a layer that ran up to there. The tiles stay
    /// until the next step, which ends the notes of those it leaves dark.
    fn stand_at(_state: &mut Self, _step: usize) {}

    /// Counts a step for which the tiles stand still.
    fn pass_step(state: &mut Self) {
        if let Some((step, _)) = Self::step_in_cycle(state) {
            Self::stand_at(state, step + 1);
        }
    }

    /// Whether the behavior has a world that moves by itself, which Freeze Grid stops; one that only
    /// plays what is pressed goes on stepping, and counts no steps while its layer is paused.
    fn moves_by_itself() -> bool {
        true
    }

    /// What a restart with `config` keeps of the running world, and the config it starts with.
    fn restart_with(_state: &Self, config: Value) -> (KeptAtRestart, Value) {
        (KeptAtRestart::Nothing, config)
    }

    /// Forgets the presses kept for the step to come, as Stop does: those that already sounded
    /// live ahead of it, so it does not play them again, and those still waiting to play on it. A
    /// restart keeps them; only Stop forgets them.
    fn forget_presses_ahead(_state: &mut Self) {}

    /// The notes the layer's steps struck have ended under the keys still down, as at a pause or a
    /// restart: those the player still holds are struck again by the next step.
    fn strike_held_presses_again(_state: &mut Self) {}

    /// Before a restart, ends the recording of the presses still down, in time with `phase`; their
    /// keys stay down. A press that sounded ahead of the step to come goes on recording there.
    fn end_recorded_presses(_state: &mut Self, _phase: StepPhase) {}

    /// Takes over from `before`, the world this one starts over from, which counts at the same step,
    /// the keys still down and which presses already played live ahead of the step to come, so that
    /// step does not play them again.
    fn keep_presses(_state: &mut Self, _before: &Self) {}

    /// Sets the settings row `key` to `value`, already fitted to the row, on the running world,
    /// keeping the world as it is; false, changing nothing, for a row the world must start over
    /// for.
    fn set_setting(_state: &mut Self, _key: &str, _value: &Value) -> bool {
        false
    }
}
