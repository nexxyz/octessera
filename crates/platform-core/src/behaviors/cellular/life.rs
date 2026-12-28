use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behaviors::native_impl::config_items::{
    action_item, clear_grid_item, number_item, spawn_step_item,
};
use crate::behaviors::native_impl::state_codec::{
    number_field, present_array_items, restore_trigger_values,
};
use crate::behaviors::{interval_due, BehaviorWorld};
use crate::grid::{grid_index, offset_tile, GRID_HEIGHT, GRID_WIDTH};
use rand::seq::SliceRandom;
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const TILE_COUNT: usize = GRID_WIDTH * GRID_HEIGHT;

fn trigger_types_from_tiles(previous: &[bool], next: &[bool]) -> Vec<TileTriggerType> {
    (0..TILE_COUNT)
        .map(|index| match (previous[index], next[index]) {
            (false, true) => TileTriggerType::Activate,
            (true, false) => TileTriggerType::Deactivate,
            (true, true) | (false, false) => TileTriggerType::None,
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifeState {
    pub width: usize,
    pub height: usize,
    pub cells: Vec<bool>,
    #[serde(default, skip_serializing, skip_deserializing)]
    pub generation: usize,
    #[serde(rename = "randomCellsPerTick")]
    pub random_cells_per_tick: usize,
    #[serde(rename = "randomTickInterval")]
    pub random_tick_interval: usize,
    #[serde(rename = "gliderSpawnInterval", default)]
    pub glider_spawn_interval: usize,
    #[serde(rename = "spawnStep")]
    pub spawn_step: usize,
    #[serde(rename = "tickCounter", default, skip_serializing, skip_deserializing)]
    pub tick_counter: usize,
    #[serde(rename = "triggerTypes")]
    pub trigger_types: Vec<TileTriggerType>,
}

/// How many cells Seed Random adds while Count is 0, so the action always wakes the grid.
const SPAWN_RANDOM_AT_COUNT_0: usize = 6;

impl BehaviorWorld for LifeState {
    fn init(config: Value) -> Result<LifeState, String> {
        Ok(from_value(&config))
    }

    fn on_input(state: LifeState, input: DeviceInput, _context: &mut BehaviorContext) -> LifeState {
        match input {
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "spawnRandom" =>
            {
                let mut next = state.clone();
                let count = match next.random_cells_per_tick {
                    0 => SPAWN_RANDOM_AT_COUNT_0,
                    count => count,
                };
                spawn_random_cells(&mut next.cells, count);
                next.trigger_types = trigger_types_from_tiles(&state.cells, &next.cells);
                next
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "spawnGlider" =>
            {
                let mut next = state.clone();
                spawn_glider(&mut next.cells, &mut next.trigger_types, random_corner());
                next.trigger_types = trigger_types_from_tiles(&state.cells, &next.cells);
                next
            }
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let mut next = state.clone();
                let index = grid_index(x, y);
                next.cells[index] = !next.cells[index];
                next.trigger_types = vec![TileTriggerType::None; TILE_COUNT];
                next
            }
            _ => state,
        }
    }

    fn on_tick(state: LifeState, _context: &mut BehaviorContext) -> LifeState {
        let mut next_cells = state.cells.clone();
        let mut trigger_types = vec![TileTriggerType::None; TILE_COUNT];

        for y in 0..GRID_HEIGHT {
            for x in 0..GRID_WIDTH {
                let index = grid_index(x, y);
                let alive = state.cells[index];
                let neighbors = count_neighbors(&state.cells, x, y);
                let next_alive = if alive {
                    neighbors == 2 || neighbors == 3
                } else {
                    neighbors == 3
                };
                next_cells[index] = next_alive;
                trigger_types[index] = match (alive, next_alive) {
                    (false, true) => TileTriggerType::Activate,
                    (true, false) => TileTriggerType::Deactivate,
                    (true, true) => TileTriggerType::Stable,
                    (false, false) => TileTriggerType::None,
                };
            }
        }

        let next_tick_counter = state.tick_counter.saturating_add(1);
        if state.random_cells_per_tick > 0
            && interval_due(
                state.tick_counter,
                state.random_tick_interval,
                state.spawn_step,
            )
        {
            let previous = next_cells.clone();
            spawn_random_cells(&mut next_cells, state.random_cells_per_tick);
            for index in 0..TILE_COUNT {
                if !previous[index] && next_cells[index] {
                    trigger_types[index] = TileTriggerType::Activate;
                }
            }
        }

        if interval_due(
            state.tick_counter,
            state.glider_spawn_interval,
            state.spawn_step,
        ) {
            spawn_glider(&mut next_cells, &mut trigger_types, random_corner());
        }

        LifeState {
            width: state.width,
            height: state.height,
            cells: next_cells,
            generation: state.generation.saturating_add(1),
            random_cells_per_tick: state.random_cells_per_tick,
            random_tick_interval: state.random_tick_interval,
            glider_spawn_interval: state.glider_spawn_interval,
            spawn_step: state.spawn_step,
            tick_counter: next_tick_counter,
            trigger_types,
        }
    }

    fn render_model(state: &LifeState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: state.cells.clone(),
            palette: crate::BehaviorRenderPalette {
                active: crate::palette::BEHAVIOR_PRIMARY_MAGENTA,
                inactive: crate::palette::BEHAVIOR_DIM_GREEN,
                stable: crate::palette::BEHAVIOR_PRIMARY_YELLOW,
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: None,
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "randomTickInterval" => state.random_tick_interval = number as usize,
            "spawnStep" => state.spawn_step = number as usize,
            "randomCellsPerTick" => state.random_cells_per_tick = number as usize,
            "gliderSpawnInterval" => state.glider_spawn_interval = number as usize,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("randomTickInterval", "Interval", 0, 20, 1),
            spawn_step_item(
                "spawnStep",
                &[
                    &["randomTickInterval", "randomCellsPerTick"],
                    &["gliderSpawnInterval"],
                ],
            ),
            number_item("randomCellsPerTick", "Count", 0, 20, 1),
            number_item("gliderSpawnInterval", "Glider Interval", 0, 20, 1),
            action_item("spawnRandom", "Seed Random"),
            action_item("spawnGlider", "Add Glider"),
            clear_grid_item(),
        ]
    }

    fn clear_grid(state: &mut Self) {
        let previous = state.cells.clone();
        state.cells.fill(false);
        state.trigger_types = trigger_types_from_tiles(&previous, &state.cells);
    }

    fn restore(data: Value) -> Result<LifeState, String> {
        Ok(from_value(&data))
    }

    fn step_in_cycle(state: &Self) -> Option<(usize, usize)> {
        let spawns = state.random_cells_per_tick > 0;
        let cells = if spawns {
            state.random_tick_interval
        } else {
            0
        };
        let cycle = both_repeat_after(cells, state.glider_spawn_interval);
        Some((state.tick_counter, cycle))
    }

    fn stand_at(state: &mut Self, step: usize) {
        state.tick_counter = step;
    }
}

/// The steps after which two Intervals come round together; one that is off, at 0, does not count.
fn both_repeat_after(one: usize, other: usize) -> usize {
    let (one, other) = (one.max(1), other.max(1));
    (1..=other)
        .map(|rounds| one * rounds)
        .find(|steps| steps.is_multiple_of(other))
        .unwrap_or(one)
}

/// Stamps a glider into a corner, mirrored by `flip_x` and `flip_y` so it flies out of that corner.
fn seed_glider(cells: &mut [bool], flip_x: bool, flip_y: bool) {
    for (dx, dy) in [(1, 0), (2, 1), (0, 2), (1, 2), (2, 2)] {
        let x = if flip_x { GRID_WIDTH - 1 - dx } else { dx };
        let y = if flip_y { GRID_HEIGHT - 1 - dy } else { dy };
        cells[grid_index(x, y)] = true;
    }
}

fn seed_blinker(cells: &mut [bool]) {
    for (x, y) in [(4, 5), (5, 5), (6, 5)] {
        cells[grid_index(x, y)] = true;
    }
}

/// Which way a glider is mirrored, so it flies in from a random corner of the layer's stream.
fn random_corner() -> (bool, bool) {
    let mut rng = crate::behavior_random::rng();
    (rng.gen(), rng.gen())
}

fn spawn_glider(
    cells: &mut [bool],
    trigger_types: &mut [TileTriggerType],
    (flip_x, flip_y): (bool, bool),
) {
    let previous = cells.to_vec();
    seed_glider(cells, flip_x, flip_y);
    for index in 0..TILE_COUNT {
        if !previous[index] && cells[index] {
            trigger_types[index] = TileTriggerType::Activate;
        }
    }
}

fn from_value(data: &Value) -> LifeState {
    let cells = present_array_items(data, "cells")
        .map(normalize_cells)
        .unwrap_or_else(|| {
            let mut cells = vec![false; TILE_COUNT];
            seed_blinker(&mut cells);
            cells
        });
    LifeState {
        width: GRID_WIDTH,
        height: GRID_HEIGHT,
        cells,
        generation: 0,
        random_cells_per_tick: number_field(data, "randomCellsPerTick", 0, 0, 20) as usize,
        random_tick_interval: number_field(data, "randomTickInterval", 1, 0, 20) as usize,
        glider_spawn_interval: number_field(data, "gliderSpawnInterval", 0, 0, 20) as usize,
        spawn_step: number_field(data, "spawnStep", 0, 0, 63) as usize,
        tick_counter: 0,
        trigger_types: restore_trigger_values(present_array_items(data, "triggerTypes")),
    }
}

fn normalize_cells(cells: &[Value]) -> Vec<bool> {
    let mut cells = cells
        .iter()
        .map(|cell| cell.as_bool().unwrap_or(false))
        .collect::<Vec<_>>();
    cells.resize(TILE_COUNT, false);
    cells
}

fn spawn_random_cells(cells: &mut [bool], count: usize) {
    let mut available = cells
        .iter()
        .enumerate()
        .filter_map(|(index, cell)| (!*cell).then_some(index))
        .collect::<Vec<_>>();
    available.shuffle(&mut crate::behavior_random::rng());
    for index in available.into_iter().take(count) {
        cells[index] = true;
    }
}

fn count_neighbors(cells: &[bool], x: usize, y: usize) -> usize {
    let mut count = 0;
    for offset_y in -1isize..=1 {
        for offset_x in -1isize..=1 {
            if offset_x == 0 && offset_y == 0 {
                continue;
            }
            if offset_tile(x, y, offset_x, offset_y).is_some_and(|index| cells[index]) {
                count += 1;
            }
        }
    }
    count
}

#[cfg(test)]
mod life_tests;
