use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behaviors::native_impl::config_items::{
    action_item, clear_grid_item, number_item, spawn_step_item,
};
use crate::behaviors::native_impl::grid_transitions::{trigger_types_from_tiles, TILE_COUNT};
use crate::behaviors::native_impl::state_codec::{
    number_field, present_array_items, restore_trigger_values,
};
use crate::behaviors::{interval_due, BehaviorWorld};
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrainState {
    pub cells: Vec<u8>,
    #[serde(default, skip_serializing, skip_deserializing)]
    pub generation: usize,
    #[serde(rename = "triggerTypes")]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "fireThreshold")]
    pub fire_threshold: usize,
    #[serde(rename = "randomSeedCells")]
    pub random_seed_cells: usize,
    #[serde(rename = "seedInterval")]
    pub seed_interval: usize,
    #[serde(rename = "spawnStep")]
    pub spawn_step: usize,
    #[serde(rename = "tickCounter", default, skip_serializing, skip_deserializing)]
    pub tick_counter: usize,
}

impl BehaviorWorld for BrainState {
    fn init(config: Value) -> Result<BrainState, String> {
        Ok(from_value(&config))
    }

    fn on_input(
        state: BrainState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> BrainState {
        match input {
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "seedRandom" =>
            {
                let mut next = state.clone();
                next.trigger_types = vec![TileTriggerType::None; TILE_COUNT];
                seed_clump(
                    &mut next.cells,
                    &mut next.trigger_types,
                    next.fire_threshold,
                    next.random_seed_cells.max(1),
                    crate::behavior_random::rng().gen_range(0..TILE_COUNT),
                );
                let previous = state
                    .cells
                    .iter()
                    .map(|cell| *cell == 1)
                    .collect::<Vec<_>>();
                let current = next.cells.iter().map(|cell| *cell == 1).collect::<Vec<_>>();
                next.trigger_types = trigger_types_from_tiles(&previous, &current);
                next
            }
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let mut next = state.clone();
                let index = grid_index(x, y);
                next.cells[index] = if next.cells[index] == 1 { 0 } else { 1 };
                let previous = state
                    .cells
                    .iter()
                    .map(|cell| *cell == 1)
                    .collect::<Vec<_>>();
                let current = next.cells.iter().map(|cell| *cell == 1).collect::<Vec<_>>();
                next.trigger_types = trigger_types_from_tiles(&previous, &current);
                next
            }
            _ => state,
        }
    }

    fn on_tick(state: BrainState, _context: &mut BehaviorContext) -> BrainState {
        let mut cells = vec![0; TILE_COUNT];
        let mut trigger_types = vec![TileTriggerType::None; TILE_COUNT];
        for y in 0..GRID_HEIGHT {
            for x in 0..GRID_WIDTH {
                let index = grid_index(x, y);
                let cell = state.cells[index];
                let neighbors = brain_neighbors(&state.cells, x, y);
                if cell == 0 && neighbors == state.fire_threshold {
                    cells[index] = 1;
                    trigger_types[index] = TileTriggerType::Activate;
                } else if cell == 1 {
                    cells[index] = 2;
                    trigger_types[index] = TileTriggerType::Deactivate;
                }
            }
        }
        let tick_counter = state.tick_counter.saturating_add(1);
        if state.random_seed_cells > 0
            && interval_due(state.tick_counter, state.seed_interval, state.spawn_step)
        {
            seed_clump(
                &mut cells,
                &mut trigger_types,
                state.fire_threshold,
                state.random_seed_cells,
                crate::behavior_random::rng().gen_range(0..TILE_COUNT),
            );
        }
        BrainState {
            cells,
            trigger_types,
            generation: state.generation.saturating_add(1),
            tick_counter,
            ..state
        }
    }

    fn restore(data: Value) -> Result<BrainState, String> {
        Ok(from_value(&data))
    }

    fn render_model(state: &BrainState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: state.cells.iter().map(|cell| *cell == 1).collect(),
            palette: crate::BehaviorRenderPalette {
                active: crate::palette::WHITE,
                inactive: crate::palette::BLACK,
                stable: crate::palette::BLUE,
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: None,
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "fireThreshold" => state.fire_threshold = number as usize,
            "seedInterval" => state.seed_interval = number as usize,
            "spawnStep" => state.spawn_step = number as usize,
            "randomSeedCells" => state.random_seed_cells = number as usize,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("fireThreshold", "Fire Threshold", 1, 4, 1),
            number_item("seedInterval", "Interval", 0, 30, 1),
            spawn_step_item("spawnStep", &[&["seedInterval"]]),
            number_item("randomSeedCells", "Count", 0, 20, 1),
            action_item("seedRandom", "Seed Random"),
            clear_grid_item(),
        ]
    }

    fn clear_grid(state: &mut Self) {
        let previous = state.cells.iter().map(|cell| *cell == 1);
        let previous = previous.collect::<Vec<_>>();
        state.cells.fill(0);
        state.trigger_types = trigger_types_from_tiles(&previous, &[false; TILE_COUNT]);
    }

    fn step_in_cycle(state: &Self) -> Option<(usize, usize)> {
        let seeds = state.random_seed_cells > 0;
        let interval = if seeds { state.seed_interval } else { 0 };
        Some((state.tick_counter, interval))
    }

    fn stand_at(state: &mut Self, step: usize) {
        state.tick_counter = step;
    }
}

fn brain_neighbors(cells: &[u8], x: usize, y: usize) -> usize {
    let mut count = 0;
    for dy in -1isize..=1 {
        for dx in -1isize..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nx = ((x as isize + dx + GRID_WIDTH as isize) % GRID_WIDTH as isize) as usize;
            let ny = ((y as isize + dy + GRID_HEIGHT as isize) % GRID_HEIGHT as isize) as usize;
            if cells[grid_index(nx, ny)] == 1 {
                count += 1;
            }
        }
    }
    count
}

fn from_value(data: &Value) -> BrainState {
    BrainState {
        cells: normalize_cells(present_array_items(data, "cells")),
        generation: 0,
        trigger_types: restore_trigger_values(present_array_items(data, "triggerTypes")),
        fire_threshold: number_field(data, "fireThreshold", 2, 1, 4) as usize,
        random_seed_cells: number_field(data, "randomSeedCells", 2, 0, 20) as usize,
        seed_interval: number_field(data, "seedInterval", 2, 0, 30) as usize,
        spawn_step: number_field(data, "spawnStep", 0, 0, 63) as usize,
        tick_counter: 0,
    }
}

fn normalize_cells(cells: Option<&[Value]>) -> Vec<u8> {
    let mut cells = cells
        .unwrap_or_default()
        .iter()
        .map(|cell| cell.as_u64().unwrap_or(0).min(2) as u8)
        .collect::<Vec<_>>();
    cells.resize(TILE_COUNT, 0);
    cells
}

/// Plants Count plus Fire Threshold minus 1 firing cells around the resting tile `center`:
/// Fire Threshold of them on its neighbors below and beside it, so it fires on the next step at
/// any Fire Threshold, and the rest on the nearest tiles that don't touch it.
fn seed_clump(
    cells: &mut [u8],
    trigger_types: &mut [TileTriggerType],
    fire_threshold: usize,
    count: usize,
    center: usize,
) {
    let (cx, cy) = (center % GRID_WIDTH, center / GRID_WIDTH);
    let wrapped =
        |x: usize, dx: isize, size: usize| (x as isize + dx).rem_euclid(size as isize) as usize;
    let distance = |index: usize| {
        let gap = |a: usize, b: usize, size: usize| a.abs_diff(b).min(size - a.abs_diff(b));
        gap(index % GRID_WIDTH, cx, GRID_WIDTH).max(gap(index / GRID_WIDTH, cy, GRID_HEIGHT))
    };
    let neighbors = [(-1, -1), (0, -1), (1, -1), (-1, 0)]
        .into_iter()
        .take(fire_threshold)
        .map(|(dx, dy)| grid_index(wrapped(cx, dx, GRID_WIDTH), wrapped(cy, dy, GRID_HEIGHT)));
    let mut apart = (0..TILE_COUNT)
        .filter(|index| distance(*index) >= 2)
        .collect::<Vec<_>>();
    apart.sort_by_key(|index| (distance(*index), *index));
    for index in neighbors.chain(apart.into_iter().take(count.saturating_sub(1))) {
        if cells[index] == 0 {
            cells[index] = 1;
            trigger_types[index] = TileTriggerType::Activate;
        }
    }
}

#[cfg(test)]
mod tests;
