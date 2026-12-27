use super::native_impl::state_codec;
use crate::behavior::{
    ActionAnswer, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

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

    fn render_model(state: &Self) -> BehaviorRenderModel;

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
    fn reset_transport_phase(_state: &mut Self) {}

    /// Takes over `steps`, the steps the layer has played since Play, for a world that starts while
    /// the transport runs and counts the song's steps.
    fn join_song(_state: &mut Self, _steps: usize) {}

    /// The step the behavior plays next in the cycle it counts its layer's steps through, and that
    /// cycle's length; None for a world that counts none.
    fn step_in_cycle(_state: &Self) -> Option<(usize, usize)> {
        None
    }

    /// Lets what the behavior counts go on with step `step` of a layer that ran since Play. The
    /// next step ends the notes of the tiles that leaves dark.
    fn stand_at(_state: &mut Self, _step: usize) {}

    /// Counts `steps` steps the behavior did not get, so it goes on where it would be with them.
    fn pass_steps(state: &mut Self, steps: usize) {
        if let Some((step, _)) = Self::step_in_cycle(state) {
            Self::stand_at(state, step + steps);
        }
    }

    /// Forgets the presses kept for the step to come, as Stop does: those that already sounded
    /// live ahead of it, so it does not play them again, and those still waiting to play on it. A
    /// restart keeps them; only Stop forgets them.
    fn forget_presses_ahead(_state: &mut Self) {}

    /// Sets the settings row `key` to `value`, already fitted to the row, on the running world,
    /// keeping the world as it is; false, changing nothing, for a row the world must start over
    /// for.
    fn set_setting(_state: &mut Self, _key: &str, _value: &Value) -> bool {
        false
    }
}
