use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behaviors::native_impl::config_items::{action_item, number_item};
use crate::behaviors::native_impl::grid_transitions::lit_trigger_types;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::{
    number_field, present_array_items, restore_trigger_types,
};
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, offset_tile, GRID_HEIGHT, GRID_WIDTH};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A world where no cell has moved on for this many ticks is frozen, so it starts afresh.
const STALL_TICKS: u8 = 8;
/// The state a resting cell moves into; its tiles light, so the waves show as moving fronts.
const FRONT: u8 = 1;
/// Range 2 sees 24 neighbors against Range 1's 8; each Threshold step asks for 4 times as many, as 3 times lets Threshold 1 lock into turning.
const RANGE_2_SCALE: u8 = 4;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CyclicState {
    pub cells: Vec<u8>,
    pub ages: Vec<u8>,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    pub states: u8,
    pub threshold: u8,
    pub range: u8,
}

impl BehaviorWorld for CyclicState {
    fn init(config: Value) -> Result<CyclicState, String> {
        let (mut state, has_cells) = state_from_config(config);
        if !has_cells {
            seed_cycle(&mut state);
        }
        state.trigger_types = triggers(&state.cells, &state.cells);
        Ok(state)
    }

    fn restore(data: Value) -> Result<CyclicState, String> {
        let (mut state, has_cells) = state_from_config(data);
        if !has_cells {
            seed_cycle(&mut state);
        }
        state.trigger_types = triggers(&state.cells, &state.cells);
        Ok(state)
    }

    fn on_input(
        mut state: CyclicState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> CyclicState {
        let previous = state.cells.clone();
        let pressed = match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let index = grid_index(x, y);
                state.cells[index] = FRONT;
                state.ages[index] = 0;
                Some(index)
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "seedCycle" =>
            {
                seed_cycle(&mut state);
                None
            }
            _ => return state,
        };
        state.trigger_types = triggers(&previous, &state.cells);
        if let Some(index) = pressed {
            state.trigger_types[index] = TileTriggerType::Activate;
        }
        state
    }

    fn on_tick(mut state: CyclicState, _context: &mut BehaviorContext) -> CyclicState {
        let previous = state.cells.clone();
        let mut next = state.cells.clone();
        let mut ages = state.ages.clone();
        let mut rng = crate::behavior_random::rng();
        let needed = state.threshold * RANGE_2_SCALE.pow(u32::from(state.range - 1));
        for y in 0..GRID_HEIGHT {
            for x in 0..GRID_WIDTH {
                let index = grid_index(x, y);
                let target = (previous[index] + 1) % state.states;
                let support = count_neighbors(&previous, x, y, target, state.range);
                if support >= needed || rng.gen_range(0..needed) < support {
                    next[index] = target;
                    ages[index] = 0;
                } else {
                    ages[index] = ages[index].saturating_add(1);
                }
            }
        }
        state.cells = next;
        state.ages = ages;
        if !state.cells.contains(&FRONT)
            || !can_move(&state)
            || state.ages.iter().all(|age| *age >= STALL_TICKS)
        {
            seed_cycle(&mut state);
        }
        state.trigger_types = triggers(&previous, &state.cells);
        state
    }

    fn render_model(state: &CyclicState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: state.cells.iter().map(|cell| *cell == FRONT).collect(),
            palette: crate::BehaviorRenderPalette {
                active: [255, 120, 220],
                inactive: crate::palette::BLACK,
                stable: [80, 180, 255],
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: None,
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_u64().unwrap_or(0) as u8;
        match key {
            "states" => {
                state.states = number;
                state.cells.iter_mut().for_each(|cell| *cell %= number);
            }
            "threshold" => state.threshold = number,
            "range" => state.range = number,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("states", "States", 3, 8, 1),
            number_item("threshold", "Threshold", 1, 8, 1),
            number_item("range", "Range", 1, 2, 1),
            action_item("seedCycle", "Seed Random"),
        ]
    }
}

fn state_from_config(config: Value) -> (CyclicState, bool) {
    let has_cells = present_array_items(&config, "cells").is_some();
    let states = number_field(&config, "states", 4, 3, 8) as u8;
    let state = CyclicState {
        cells: normalize_cells(
            present_array_items(&config, "cells").unwrap_or_default(),
            states,
        ),
        ages: normalize_ages(present_array_items(&config, "ages").unwrap_or_default()),
        trigger_types: restore_trigger_types(None),
        states,
        threshold: number_field(&config, "threshold", 2, 1, 8) as u8,
        range: number_field(&config, "range", 1, 1, 2) as u8,
    };
    (state, has_cells)
}

fn normalize_cells(cells: &[Value], states: u8) -> Vec<u8> {
    let mut cells = cells
        .iter()
        .map(|cell| (cell.as_u64().unwrap_or(0).min(255) as u8) % states)
        .collect::<Vec<_>>();
    cells.resize(TILE_COUNT, 0);
    cells
}

/// Whether any cell has a neighbor in its next state: a world where none has can never move again,
/// and one with no front left can never light up again, since only a front makes a new one.
fn can_move(state: &CyclicState) -> bool {
    (0..TILE_COUNT).any(|index| {
        let target = (state.cells[index] + 1) % state.states;
        let (x, y) = (index % GRID_WIDTH, index / GRID_WIDTH);
        count_neighbors(&state.cells, x, y, target, state.range) > 0
    })
}

fn normalize_ages(ages: &[Value]) -> Vec<u8> {
    let mut ages = ages
        .iter()
        .map(|age| age.as_u64().unwrap_or(0).min(u8::MAX.into()) as u8)
        .collect::<Vec<_>>();
    ages.resize(TILE_COUNT, 0);
    ages
}

/// Scatters every state across the grid: a fresh mix the waves can organize into spirals.
fn seed_cycle(state: &mut CyclicState) {
    let mut rng = crate::behavior_random::rng();
    for (cell, age) in state.cells.iter_mut().zip(&mut state.ages) {
        *cell = rng.gen_range(0..state.states);
        *age = 0;
    }
}

fn count_neighbors(cells: &[u8], x: usize, y: usize, target: u8, range: u8) -> u8 {
    let mut count = 0;
    let range = isize::from(range);
    for dy in -range..=range {
        for dx in -range..=range {
            if dx == 0 && dy == 0 {
                continue;
            }
            if offset_tile(x, y, dx, dy).is_some_and(|index| cells[index] == target) {
                count += 1;
            }
        }
    }
    count
}

fn triggers(previous: &[u8], next: &[u8]) -> Vec<TileTriggerType> {
    lit_trigger_types(previous, next, |cell| cell == FRONT)
}

#[cfg(test)]
mod tests;
