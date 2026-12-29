use crate::behavior::{BehaviorContext, BehaviorRenderModel, DeviceInput};
use crate::behaviors::{BehaviorWorld, LitTile, PlayStyle};
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const TILE_COUNT: usize = GRID_WIDTH * GRID_HEIGHT;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoneState {
    pub tiles: Vec<bool>,
}

impl BehaviorWorld for NoneState {
    fn play_style() -> PlayStyle {
        PlayStyle::ImmediatePlay
    }

    fn lit_tile() -> LitTile {
        LitTile::Silent
    }

    fn draws_random_numbers() -> bool {
        false
    }

    fn init(_config: Value) -> Result<NoneState, String> {
        Ok(NoneState {
            tiles: vec![false; TILE_COUNT],
        })
    }

    fn on_input(
        state: NoneState,
        _input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> NoneState {
        state
    }

    fn on_tick(state: NoneState, _context: &mut BehaviorContext) -> NoneState {
        state
    }

    fn render_model(_state: &NoneState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: vec![false; TILE_COUNT],
            palette: crate::BehaviorRenderPalette {
                active: crate::palette::GRAY,
                inactive: crate::palette::BLACK,
                stable: crate::palette::GRAY,
            },
            trigger_types: None,
            tile_colors: None,
            tile_intensities: None,
        }
    }

    fn save(state: &NoneState) -> Result<Value, String> {
        serde_json::to_value(state).map_err(|error| error.to_string())
    }

    /// A None layer holds nothing but its dark grid, so whatever was saved loads as that.
    fn restore(data: Value) -> Result<NoneState, String> {
        NoneState::init(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn none_ignores_inputs_and_ticks() {
        let state = NoneState::init(Value::Null).unwrap();
        assert_eq!(state.tiles.len(), TILE_COUNT);
        assert!(state.tiles.iter().all(|tile| !tile));

        let mut context = BehaviorContext::new();
        for input in [
            DeviceInput::GridPress { x: 2, y: 3 },
            DeviceInput::GridRelease { x: 2, y: 3 },
            DeviceInput::EncoderTurn { delta: 1, id: None },
        ] {
            assert_eq!(
                NoneState::on_input(state.clone(), input, &mut context),
                state
            );
        }
        assert_eq!(NoneState::on_tick(state.clone(), &mut context), state);
    }

    #[test]
    fn none_render_and_serialization_match_contract() {
        let state = NoneState::init(Value::Null).unwrap();
        let model = NoneState::render_model(&state);
        assert!(model.tiles.iter().all(|tile| !tile));
        assert!(model.trigger_types.is_none());

        let raw = NoneState::save(&state).unwrap();
        assert_eq!(NoneState::restore(raw).unwrap(), state);
    }
}
