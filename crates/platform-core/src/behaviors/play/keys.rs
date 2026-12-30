use crate::behavior::{
    BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput, GridInteraction,
    TileTriggerType, DEFAULT_TILE_INTENSITY,
};
use crate::behaviors::native_impl::config_items::enum_item;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::field;
use crate::behaviors::native_impl::tile_strength::default_intensities;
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
    /// How hard the last press of each tile was played.
    #[serde(skip, default = "default_intensities")]
    tile_intensities: [u8; TILE_COUNT],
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
        if is_press {
            let intensity = context.press_intensity.unwrap_or(DEFAULT_TILE_INTENSITY);
            // Presses of one tile that wait for one step strike it once, at the loudest.
            state.tile_intensities[index] = if !live && state.pressed_tiles[index] {
                intensity.max(state.tile_intensities[index])
            } else {
                intensity
            };
        }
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
            tile_intensities: (state.tile_intensities != default_intensities())
                .then_some(state.tile_intensities),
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
        tile_intensities: default_intensities(),
        quantize: field(data, "quantize")
            .and_then(|value| KeysQuantize::deserialize(value).ok())
            .unwrap_or(KeysQuantize::Immediate),
    }
}

#[cfg(test)]
mod tests;
