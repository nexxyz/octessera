use crate::behavior::{
    BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput, GridInteraction,
    TileTriggerType,
};
use crate::behaviors::native_impl::config_items::enum_item;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::field;
use crate::behaviors::{BehaviorWorld, LitTile, PlayStyle};
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeysState {
    pub tiles: Vec<bool>,
    #[serde(rename = "triggerTypes")]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "heldTiles")]
    pub held_tiles: Vec<bool>,
    /// Step quantize: tiles pressed since the last step, so a tap released before it still plays.
    #[serde(default, skip_serializing)]
    pub pressed_tiles: Vec<bool>,
    /// Tiles whose key went down live, so their release lets it up live whatever the quantize.
    #[serde(default, skip_serializing)]
    pub live_keys: Vec<bool>,
    /// Tiles a step struck that were down at a pause or a restart: the next step strikes them again if
    /// they still are.
    #[serde(default, skip_serializing)]
    pub strikes_again: Vec<bool>,
    pub quantize: KeysQuantize,
}

crate::wire_name_enum! {
    /// Whether a Keys press sounds at once or waits for the next step.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
    // Loads through rename_all and saves through the names below; wire_name_enum_tables pins that they agree.
    #[serde(rename_all = "lowercase")]
    pub enum KeysQuantize {
        Immediate => "immediate",
        Step => "step",
    }
}

impl BehaviorWorld for KeysState {
    fn play_style() -> PlayStyle {
        PlayStyle::ImmediatePlay
    }

    fn lit_tile() -> LitTile {
        LitTile::Silent
    }

    fn draws_random_numbers() -> bool {
        false
    }

    fn grid_interaction() -> GridInteraction {
        GridInteraction::Momentary
    }

    fn init(config: Value) -> Result<KeysState, String> {
        Ok(from_value(&config))
    }

    /// A saved Keys layer keeps only its quantize: no key is still held after a load.
    fn restore(data: Value) -> Result<KeysState, String> {
        Ok(from_value(&data))
    }

    /// Keys at immediate quantize plays each press live, its key down until its release; at step
    /// quantize a press waits for the next step while the transport runs and plays live while it
    /// is stopped or paused, as there is no step to wait for; let go there, one still waiting goes, and
    /// one a step struck goes dark.
    fn on_input(
        mut state: KeysState,
        input: DeviceInput,
        context: &mut BehaviorContext,
    ) -> KeysState {
        let (x, y, is_press) = match input {
            DeviceInput::GridPress { x, y } => (x, y, true),
            DeviceInput::GridRelease { x, y } => (x, y, false),
            _ => return state,
        };
        if x >= GRID_WIDTH || y >= GRID_HEIGHT {
            return state;
        }
        let index = grid_index(x, y);
        let stands_still = context.step_phase.stands_still();
        for marks in [
            &mut state.live_keys,
            &mut state.pressed_tiles,
            &mut state.strikes_again,
        ] {
            marks.resize(TILE_COUNT, false);
        }
        state.held_tiles[index] = is_press;
        state.strikes_again[index] = false;
        let live = if is_press {
            state.quantize == KeysQuantize::Immediate || stands_still
        } else {
            state.live_keys[index]
        };
        if live {
            state.live_keys[index] = is_press;
            state.pressed_tiles[index] = false;
            context.play_tile(x, y, is_press);
            state.tiles[index] = is_press;
            state.trigger_types = vec![TileTriggerType::None; TILE_COUNT];
            state.trigger_types[index] = if is_press {
                TileTriggerType::Activate
            } else {
                TileTriggerType::Deactivate
            };
            return state;
        }
        state.pressed_tiles[index] = is_press || state.pressed_tiles[index] && !stands_still;
        state.tiles[index] &= is_press || !stands_still;
        state
    }

    fn on_tick(state: KeysState, _context: &mut BehaviorContext) -> KeysState {
        let mut tiles = state.tiles.clone();
        let mut trigger_types = vec![TileTriggerType::None; TILE_COUNT];
        for index in 0..TILE_COUNT {
            let pressed = state.pressed_tiles.get(index) == Some(&true);
            let held = state.held_tiles[index];
            let struck = pressed || held && state.strikes_again.get(index) == Some(&true);
            let sounding = held || pressed;
            match (sounding, state.tiles[index]) {
                (true, false) => {
                    tiles[index] = true;
                    trigger_types[index] = TileTriggerType::Activate;
                }
                (true, true) if struck => trigger_types[index] = TileTriggerType::Activate,
                (false, true) => {
                    tiles[index] = false;
                    trigger_types[index] = TileTriggerType::Deactivate;
                }
                (true, true) => trigger_types[index] = TileTriggerType::Stable,
                (false, false) => {}
            }
        }
        KeysState {
            tiles,
            trigger_types,
            pressed_tiles: vec![false; TILE_COUNT],
            strikes_again: vec![false; TILE_COUNT],
            ..state
        }
    }

    /// Stop drops presses still waiting for a step, so none sounds at the next Play, and one still
    /// held goes on like one pressed while stopped, lit until it is let go; a restart that keeps
    /// playing plays them on its first step.
    fn forget_presses_ahead(state: &mut KeysState) {
        state.tiles.clone_from(&state.held_tiles);
        state.live_keys.clone_from(&state.held_tiles);
        state.pressed_tiles = vec![false; TILE_COUNT];
        state.strikes_again = vec![false; TILE_COUNT];
    }

    fn pause(state: &mut KeysState) {
        strike_held_again(state);
    }

    fn reset_transport_phase(state: &mut KeysState) {
        start_over(state);
    }

    fn keep_handmade(state: &mut KeysState, before: KeysState) {
        *state = KeysState {
            quantize: state.quantize,
            ..before
        };
        start_over(state);
    }

    fn render_model(state: &KeysState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: state.tiles.clone(),
            palette: crate::BehaviorRenderPalette {
                active: crate::palette::WHITE,
                inactive: crate::palette::BLACK,
                stable: crate::palette::YELLOW,
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: None,
        }
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![enum_item(
            "quantize",
            "Quantize",
            &KeysQuantize::ALL.map(KeysQuantize::wire_name),
        )]
    }
}

/// Only the tiles still down stay lit.
fn start_over(state: &mut KeysState) {
    for (tile, held) in state.tiles.iter_mut().zip(&state.held_tiles) {
        *tile &= held;
    }
    strike_held_again(state);
}

/// Has the next step strike the keys again that a step struck and that are still down then.
fn strike_held_again(state: &mut KeysState) {
    state.strikes_again.resize(TILE_COUNT, false);
    state.live_keys.resize(TILE_COUNT, false);
    for index in 0..TILE_COUNT {
        state.strikes_again[index] |=
            state.tiles[index] && state.held_tiles[index] && !state.live_keys[index];
    }
}

/// A Keys layer with no key down and the quantize `data` holds, immediate when it holds none
/// readable.
fn from_value(data: &Value) -> KeysState {
    KeysState {
        tiles: vec![false; TILE_COUNT],
        trigger_types: vec![TileTriggerType::None; TILE_COUNT],
        held_tiles: vec![false; TILE_COUNT],
        pressed_tiles: vec![false; TILE_COUNT],
        live_keys: vec![false; TILE_COUNT],
        strikes_again: vec![false; TILE_COUNT],
        quantize: field(data, "quantize")
            .and_then(|value| KeysQuantize::deserialize(value).ok())
            .unwrap_or(KeysQuantize::Immediate),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> BehaviorContext {
        BehaviorContext::new()
    }

    fn playing() -> BehaviorContext {
        BehaviorContext {
            step_phase: crate::StepPhase::FirstHalf,
            ..BehaviorContext::new()
        }
    }

    #[test]
    fn init_and_config_match_legacy_contract() {
        let immediate = KeysState::init(Value::Null).unwrap();
        assert_eq!(immediate.tiles.len(), TILE_COUNT);
        assert!(immediate.tiles.iter().all(|tile| !tile));
        assert_eq!(immediate.quantize, KeysQuantize::Immediate);

        let step = KeysState::init(serde_json::json!({ "quantize": "step" })).unwrap();
        assert_eq!(step.quantize, KeysQuantize::Step);
        let unreadable = KeysState::init(serde_json::json!({ "quantize": "bar" })).unwrap();
        assert_eq!(unreadable.quantize, KeysQuantize::Immediate);

        let menu = KeysState::config_menu();
        assert_eq!(menu.len(), 1);
        assert_eq!(menu[0].key, "quantize");
    }

    #[test]
    fn immediate_press_release_updates_tiles_and_trigger_types() {
        let state = KeysState::init(Value::Null).unwrap();
        let mut context = context();
        let pressed =
            KeysState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
        let index = grid_index(2, 3);
        assert!(pressed.tiles[index]);
        assert!(pressed.held_tiles[index]);
        assert_eq!(pressed.trigger_types[index], TileTriggerType::Activate);

        let released = KeysState::on_input(
            pressed,
            DeviceInput::GridRelease { x: 2, y: 3 },
            &mut context,
        );
        assert!(!released.tiles[index]);
        assert!(!released.held_tiles[index]);
        assert_eq!(released.trigger_types[index], TileTriggerType::Deactivate);
    }

    #[test]
    fn a_saved_held_key_reloads_released_with_its_quantize() {
        let state = KeysState::init(serde_json::json!({ "quantize": "step" })).unwrap();
        let mut context = playing();
        let mut held =
            KeysState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
        held = KeysState::on_tick(held, &mut context);
        assert!(held.tiles[grid_index(2, 3)]);

        let restored =
            KeysState::restore(crate::behaviors::native_impl::serialize(&held).unwrap()).unwrap();

        assert_eq!(
            restored,
            KeysState::init(serde_json::json!({ "quantize": "step" })).unwrap()
        );
    }

    #[test]
    fn step_mode_applies_held_tiles_on_tick_and_deactivates_releases() {
        let mut context = playing();
        let mut state = KeysState::init(serde_json::json!({ "quantize": "step" })).unwrap();
        state = KeysState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
        state = KeysState::on_input(state, DeviceInput::GridPress { x: 5, y: 7 }, &mut context);
        assert!(!state.tiles[grid_index(2, 3)]);
        assert!(state.held_tiles[grid_index(2, 3)]);

        let ticked = KeysState::on_tick(state, &mut context);
        assert!(ticked.tiles[grid_index(2, 3)]);
        assert!(ticked.tiles[grid_index(5, 7)]);
        assert_eq!(
            ticked.trigger_types[grid_index(2, 3)],
            TileTriggerType::Activate
        );

        let released = KeysState::on_input(
            ticked,
            DeviceInput::GridRelease { x: 2, y: 3 },
            &mut context,
        );
        let ticked = KeysState::on_tick(released, &mut context);
        assert!(!ticked.tiles[grid_index(2, 3)]);
        assert!(ticked.tiles[grid_index(5, 7)]);
        assert_eq!(
            ticked.trigger_types[grid_index(2, 3)],
            TileTriggerType::Deactivate
        );
    }

    #[test]
    fn step_mode_plays_a_tap_released_before_the_step_for_one_step() {
        let mut context = playing();
        let state = KeysState::init(serde_json::json!({ "quantize": "step" })).unwrap();
        let state = KeysState::on_input(state, DeviceInput::GridPress { x: 1, y: 1 }, &mut context);
        let state =
            KeysState::on_input(state, DeviceInput::GridRelease { x: 1, y: 1 }, &mut context);
        let index = grid_index(1, 1);

        let played = KeysState::on_tick(state, &mut context);
        assert!(played.tiles[index]);
        assert_eq!(played.trigger_types[index], TileTriggerType::Activate);
        let ended = KeysState::on_tick(played, &mut context);
        assert!(!ended.tiles[index]);
        assert_eq!(ended.trigger_types[index], TileTriggerType::Deactivate);
    }

    #[test]
    fn step_mode_plays_a_tap_on_a_still_lit_tile_again_each_step() {
        let mut context = playing();
        let mut state = KeysState::init(serde_json::json!({ "quantize": "step" })).unwrap();
        let index = grid_index(1, 1);
        for step in 0..3 {
            state = KeysState::on_input(state, DeviceInput::GridPress { x: 1, y: 1 }, &mut context);
            state =
                KeysState::on_input(state, DeviceInput::GridRelease { x: 1, y: 1 }, &mut context);
            state = KeysState::on_tick(state, &mut context);
            assert!(state.tiles[index]);
            assert_eq!(
                state.trigger_types[index],
                TileTriggerType::Activate,
                "step {step}"
            );
        }
        state = KeysState::on_input(state, DeviceInput::GridPress { x: 1, y: 1 }, &mut context);
        state = KeysState::on_tick(state, &mut context);
        assert_eq!(state.trigger_types[index], TileTriggerType::Activate);
        state = KeysState::on_tick(state, &mut context);
        assert_eq!(
            state.trigger_types[index],
            TileTriggerType::Stable,
            "a key held on keeps its note"
        );
    }

    #[test]
    fn immediate_tick_sets_stable_and_ignores_invalid_inputs() {
        let mut context = context();
        let state = KeysState::init(Value::Null).unwrap();
        let pressed = KeysState::on_input(
            state.clone(),
            DeviceInput::GridPress { x: 2, y: 3 },
            &mut context,
        );
        let ticked = KeysState::on_tick(pressed, &mut context);
        assert_eq!(
            ticked.trigger_types[grid_index(2, 3)],
            TileTriggerType::Stable
        );

        assert_eq!(
            KeysState::on_input(
                state.clone(),
                DeviceInput::EncoderTurn { delta: 1, id: None },
                &mut context
            ),
            state
        );
        assert_eq!(
            KeysState::on_input(
                state.clone(),
                DeviceInput::GridPress {
                    x: GRID_WIDTH,
                    y: 0
                },
                &mut context,
            ),
            state
        );
    }

    #[test]
    fn render_and_serialization_match_legacy_contract() {
        let mut state = KeysState::init(serde_json::json!({ "quantize": "step" })).unwrap();
        state.tiles[3] = true;
        let model = KeysState::render_model(&state);
        assert_eq!(model.trigger_types.as_ref().unwrap().len(), TILE_COUNT);

        let mut raw = serde_json::to_value(&state).unwrap();
        assert_eq!(raw["quantize"], "step");
        let restored: KeysState = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(restored.quantize, KeysQuantize::Step);
        assert!(restored.tiles[3]);
        raw["quantize"] = serde_json::json!("bar");
        assert!(serde_json::from_value::<KeysState>(raw).is_err());
    }

    #[test]
    fn step_mode_plays_presses_live_while_stopped_and_drops_waiting_taps_at_stop() {
        let mut stopped = context();
        let state = KeysState::init(serde_json::json!({ "quantize": "step" })).unwrap();
        let index = grid_index(2, 3);
        let pressed =
            KeysState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut stopped);
        assert_eq!(stopped.live_tiles, vec![(2, 3, true)]);
        assert!(pressed.tiles[index]);
        assert!(
            !pressed.pressed_tiles[index],
            "nothing waits for the next Play"
        );

        let mut running = playing();
        let released = KeysState::on_input(
            pressed,
            DeviceInput::GridRelease { x: 2, y: 3 },
            &mut running,
        );
        assert_eq!(
            running.live_tiles,
            vec![(2, 3, false)],
            "a live key lets up live"
        );
        assert!(!released.tiles[index]);

        let tapped = KeysState::on_input(
            released,
            DeviceInput::GridPress { x: 4, y: 4 },
            &mut running,
        );
        let mut tapped = KeysState::on_input(
            tapped,
            DeviceInput::GridRelease { x: 4, y: 4 },
            &mut running,
        );
        assert!(tapped.pressed_tiles[grid_index(4, 4)]);
        let mut restarted = tapped.clone();
        KeysState::reset_transport_phase(&mut restarted);
        let ticked = KeysState::on_tick(restarted, &mut running);
        assert!(
            ticked.tiles[grid_index(4, 4)],
            "a restart that keeps playing plays a tap still waiting on its first step"
        );
        KeysState::forget_presses_ahead(&mut tapped);
        KeysState::reset_transport_phase(&mut tapped);
        let ticked = KeysState::on_tick(tapped, &mut running);
        assert!(
            !ticked.tiles[grid_index(4, 4)],
            "a tap still waiting at Stop does not sound at the next Play"
        );
        let press = DeviceInput::GridPress { x: 4, y: 4 };
        let mut held = KeysState::on_input(ticked, press, &mut running);
        KeysState::forget_presses_ahead(&mut held);
        KeysState::reset_transport_phase(&mut held);
        let ticked = KeysState::on_tick(held, &mut running);
        assert_eq!(
            ticked.trigger_types[grid_index(4, 4)],
            TileTriggerType::Stable,
            "nor does one still held, which stays lit"
        );
    }
}
