use super::native_impl::state_codec;
use super::{KeptAtRestart, LitTile, Pages, PlayStyle};
use crate::behavior::{
    ActionAnswer, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    GridInteraction, StepPhase,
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

    /// How the behavior is usually played; a layer that picks it takes that style's Link setup.
    fn play_style() -> PlayStyle {
        PlayStyle::Generative
    }

    /// What it says at a step of a tile lit before and now. A tile going on or off it reports by its
    /// render model's trigger types, or by the change alone where it sets none.
    fn lit_tile() -> LitTile {
        LitTile::StaysOn
    }

    /// Whether it draws random numbers, which Build's Seeded repeats.
    fn draws_random_numbers() -> bool {
        true
    }

    /// Whether a drag across the grid paints tiles or plays each as a key held down.
    fn grid_interaction() -> GridInteraction {
        GridInteraction::Paint
    }

    /// Saved settings that a behavior action turns but that have no settings row of their own; a
    /// settings change keeps them like the rows.
    fn action_setting_keys() -> &'static [&'static str] {
        &[]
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

    /// Turns to the page due where `stand_at` put it, for a scan line that reads it before the step
    /// to come.
    fn play_page_due(_state: &mut Self) {}

    /// What the grid shows while the page seen is not the one that plays.
    fn seen_model(state: &Self) -> BehaviorRenderModel {
        Self::render_model(state)
    }

    /// The level the player gave tile `x`, `y`, for the OLED; None for a behavior that sets the levels of
    /// its tiles itself.
    fn tile_level_label(_state: &Self, _x: usize, _y: usize) -> Option<&'static str> {
        None
    }

    /// Whether Main turns the levels of held tiles.
    fn tile_levels_turn(_state: &Self) -> bool {
        false
    }

    /// Whether a note played elsewhere than on the grid, such as on a MIDI keyboard, would be recorded now.
    fn records_outside_tiles(_state: &Self) -> bool {
        false
    }

    /// Records a tile pressed, at an intensity, or let go elsewhere than on the grid; false when it
    /// records nothing.
    fn record_outside_tile(
        _state: &mut Self,
        _tile: usize,
        _press: Option<u8>,
        _phase: StepPhase,
    ) -> bool {
        false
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

    /// What a restart with `config` keeps of the running world, and the config it starts with.
    fn restart_with(_state: &Self, config: Value) -> (KeptAtRestart, Value) {
        (KeptAtRestart::Nothing, config)
    }

    /// Forgets the presses kept for the step to come, as Stop does: those that already sounded
    /// live ahead of it, so it does not play them again, and those still waiting to play on it. A
    /// restart keeps them; only Stop forgets them.
    fn forget_presses_ahead(_state: &mut Self) {}

    /// The behavior stands still from here, paused by itself or with the transport.
    fn pause(_state: &mut Self) {}

    /// Before a restart, ends the recording of the presses still down, in time with `phase`; their
    /// keys stay down. A press that sounded ahead of the step to come goes on recording there.
    fn end_recorded_presses(_state: &mut Self, _phase: StepPhase) {}

    /// Takes over from `before`, the world this one starts over from, which counts at the same step,
    /// what the player drew or recorded, the keys still down and which presses already played live
    /// ahead of the step to come, so that step does not play them again.
    fn keep_handmade(_state: &mut Self, _before: Self) {}

    /// Sets the settings row `key` to `value`, already fitted to the row, on the running world,
    /// keeping the world as it is; false, changing nothing, for a row the world must start over
    /// for.
    fn set_setting(_state: &mut Self, _key: &str, _value: &Value) -> bool {
        false
    }
}
