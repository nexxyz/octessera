use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behaviors::geometry::shapes::random_point_for_dla;
use crate::behaviors::native_impl::config_items::{action_item, number_item, spawn_step_item};
use crate::behaviors::native_impl::grid_transitions::{trigger_types_from_tiles, TILE_COUNT};
use crate::behaviors::native_impl::state_codec::{
    array_items, number_field, restore_trigger_values,
};
use crate::behaviors::{interval_due, BehaviorWorld};
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DlaState {
    pub cells: Vec<bool>,
    #[serde(default)]
    pub ages: Vec<u16>,
    #[serde(rename = "triggerTypes")]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "spawnInterval")]
    pub spawn_interval: usize,
    #[serde(rename = "spawnStep")]
    pub spawn_step: usize,
    #[serde(default = "default_cell_life", rename = "cellLife")]
    pub cell_life: usize,
    #[serde(rename = "tickCounter", default, skip_serializing)]
    pub tick_counter: usize,
}

const DEFAULT_CELL_LIFE: usize = 96;
const MAX_CELL_LIFE: usize = 256;
const MAX_CLUSTER: usize = 50;
const WALKER_STEPS: usize = 4 * TILE_COUNT;
/// Walkers released per spawn until one sticks.
const WALKERS: usize = 8;

fn default_cell_life() -> usize {
    DEFAULT_CELL_LIFE
}

impl BehaviorWorld for DlaState {
    fn init(config: Value) -> Result<DlaState, String> {
        let mut cells = vec![false; TILE_COUNT];
        let cx = GRID_WIDTH / 2;
        let cy = GRID_HEIGHT / 2;
        cells[grid_index(cx, cy)] = true;
        if cx + 1 < GRID_WIDTH {
            cells[grid_index(cx + 1, cy)] = true;
        }
        if cy + 1 < GRID_HEIGHT {
            cells[grid_index(cx, cy + 1)] = true;
        }
        Ok(from_settings(&config, cells))
    }

    /// A saved state read field by field, its tile lists fitted to the grid: an unreadable
    /// setting takes its default, an unreadable cell or age is empty.
    fn restore(data: Value) -> Result<DlaState, String> {
        let cells = array_items(&data, "cells")
            .unwrap_or_default()
            .iter()
            .map(|cell| cell.as_bool().unwrap_or(false))
            .collect();
        let mut state = from_settings(&data, cells);
        state.ages = array_items(&data, "ages")
            .unwrap_or_default()
            .iter()
            .map(|age| {
                age.as_u64()
                    .map_or(0, |age| age.min(u64::from(u16::MAX)) as u16)
            })
            .collect();
        (state.cells, state.ages) = normalized_cells_and_ages(&state);
        state.trigger_types = restore_trigger_values(array_items(&data, "triggerTypes"));
        Ok(state)
    }

    fn on_input(state: DlaState, input: DeviceInput, _context: &mut BehaviorContext) -> DlaState {
        let mut next = state.clone();
        let (mut cells, mut ages) = normalized_cells_and_ages(&next);
        let previous_cells = cells.clone();
        match input {
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "seedCluster" =>
            {
                seed_cluster(&mut cells, &mut ages, random_point_for_dla());
            }
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let index = grid_index(x, y);
                cells[index] = !cells[index];
                ages[index] = 0;
            }
            _ => return state,
        }
        next.cells = cells;
        next.ages = ages;
        next.trigger_types = trigger_types_from_tiles(&previous_cells, &next.cells);
        next
    }

    fn on_tick(state: DlaState, _context: &mut BehaviorContext) -> DlaState {
        let (mut cells, mut ages) = normalized_cells_and_ages(&state);
        let previous_cells = cells.clone();
        let tick_counter = state.tick_counter + 1;
        let cell_life = state.cell_life.min(MAX_CELL_LIFE);
        if cell_life > 0 {
            for (active, age) in cells.iter().zip(ages.iter_mut()) {
                if *active {
                    *age = age.saturating_add(1);
                } else {
                    *age = 0;
                }
            }
        }
        if interval_due(state.tick_counter, state.spawn_interval, state.spawn_step) {
            if cell_life == 0 && touches_rim(&cells) {
                cells.fill(false);
                ages.fill(0);
                seed_cluster(&mut cells, &mut ages, (GRID_WIDTH / 2, GRID_HEIGHT / 2));
            } else if cells.iter().filter(|cell| **cell).count() < MAX_CLUSTER {
                if let Some((x, y)) = release_walkers(&cells, None) {
                    set_cluster_cell(&mut cells, &mut ages, x, y);
                }
            } else if cell_life > 0 && outlived(&cells, &ages, cell_life) {
                let vacated = break_off_oldest(&mut cells, &mut ages);
                if let Some((x, y)) = release_walkers(&cells, vacated) {
                    set_cluster_cell(&mut cells, &mut ages, x, y);
                }
            }
        }
        if cell_life > 0 {
            let mut rng = crate::behavior_random::rng();
            for (cell, age) in cells.iter_mut().zip(ages.iter_mut()) {
                if *cell && rng.gen_range(0..cell_life) == 0 && *age > 0 {
                    *cell = false;
                    *age = 0;
                }
            }
        }
        if !cells.iter().any(|cell| *cell) {
            seed_cluster(&mut cells, &mut ages, random_point_for_dla());
        }
        let trigger_types = trigger_types_from_tiles(&previous_cells, &cells);
        DlaState {
            cells,
            ages,
            trigger_types,
            cell_life,
            tick_counter,
            ..state
        }
    }

    fn render_model(state: &DlaState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: state.cells.clone(),
            palette: crate::BehaviorRenderPalette {
                active: crate::palette::YELLOW,
                inactive: crate::palette::BLACK,
                stable: crate::palette::GREEN,
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: None,
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "spawnInterval" => state.spawn_interval = number as usize,
            "spawnStep" => state.spawn_step = number as usize,
            "cellLife" => state.cell_life = number as usize,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("spawnInterval", "Interval", 0, 20, 1),
            spawn_step_item("spawnStep", &[&["spawnInterval"]]),
            number_item("cellLife", "Cell Life", 0, 256, 1),
            action_item("seedCluster", "Plant"),
        ]
    }

    fn step_in_cycle(state: &Self) -> Option<(usize, usize)> {
        Some((state.tick_counter, state.spawn_interval))
    }

    fn stand_at(state: &mut Self, step: usize) {
        state.tick_counter = step;
    }
}

/// A world of `cells` with the settings `data` holds, each unreadable one at its default.
fn from_settings(data: &Value, cells: Vec<bool>) -> DlaState {
    let setting = |key, default, max| number_field(data, key, default, 0, max) as usize;
    DlaState {
        cells,
        ages: vec![0; TILE_COUNT],
        trigger_types: vec![TileTriggerType::None; TILE_COUNT],
        spawn_interval: setting("spawnInterval", 2, u64::from(u32::MAX)),
        spawn_step: setting("spawnStep", 0, 63),
        cell_life: setting("cellLife", DEFAULT_CELL_LIFE as u64, MAX_CELL_LIFE as u64),
        tick_counter: 0,
    }
}

fn seed_cluster(cells: &mut [bool], ages: &mut [u16], (cx, cy): (usize, usize)) {
    set_cluster_cell(cells, ages, cx, cy);
    if cx + 1 < GRID_WIDTH {
        set_cluster_cell(cells, ages, cx + 1, cy);
    }
    if cy + 1 < GRID_HEIGHT {
        set_cluster_cell(cells, ages, cx, cy + 1);
    }
}

fn set_cluster_cell(cells: &mut [bool], ages: &mut [u16], x: usize, y: usize) {
    let index = grid_index(x, y);
    cells[index] = true;
    ages[index] = 0;
}

fn normalized_cells_and_ages(state: &DlaState) -> (Vec<bool>, Vec<u16>) {
    let mut cells = state.cells.clone();
    cells.resize(TILE_COUNT, false);
    let mut ages = state.ages.clone();
    ages.resize(TILE_COUNT, 0);
    (cells, ages)
}

fn has_adjacent_cluster(cells: &[bool], x: usize, y: usize) -> bool {
    for dy in -1isize..=1 {
        for dx in -1isize..=1 {
            if dx == 0 && dy == 0 {
                continue;
            }
            let nx = x as isize + dx;
            let ny = y as isize + dy;
            if nx >= 0
                && nx < GRID_WIDTH as isize
                && ny >= 0
                && ny < GRID_HEIGHT as isize
                && cells[grid_index(nx as usize, ny as usize)]
            {
                return true;
            }
        }
    }
    false
}

fn outlived(cells: &[bool], ages: &[u16], cell_life: usize) -> bool {
    (0..TILE_COUNT).any(|index| cells[index] && usize::from(ages[index]) >= cell_life)
}

/// A full cluster whose oldest cell has outlived Cell Life loses that cell first, so the walker
/// released next sticks to what remains.
fn break_off_oldest(cells: &mut [bool], ages: &mut [u16]) -> Option<usize> {
    let oldest = (0..TILE_COUNT)
        .filter(|index| cells[*index])
        .max_by_key(|index| ages[*index])?;
    cells[oldest] = false;
    ages[oldest] = 0;
    Some(oldest)
}

/// Releases walkers from free rim tiles (any free tile once the rim is full), one after another,
/// until one wanders next to the cluster and sticks: the branching growth that gives
/// diffusion-limited aggregation its name. Nothing sticks to an empty grid, and no walker sticks
/// on `avoid`, the tile a full cluster has just lost.
fn release_walkers(cells: &[bool], avoid: Option<usize>) -> Option<(usize, usize)> {
    if !cells.contains(&true) {
        return None;
    }
    let free = (0..TILE_COUNT)
        .filter(|index| !cells[*index])
        .collect::<Vec<_>>();
    let rim = free
        .iter()
        .copied()
        .filter(|index| on_rim(index % GRID_WIDTH, index / GRID_WIDTH))
        .collect::<Vec<_>>();
    let starts = if rim.is_empty() { &free } else { &rim };
    if starts.is_empty() {
        return None;
    }
    (0..WALKERS).find_map(|_| {
        walk_to_cluster(cells, starts).filter(|(x, y)| Some(grid_index(*x, *y)) != avoid)
    })
}

fn walk_to_cluster(cells: &[bool], starts: &[usize]) -> Option<(usize, usize)> {
    let mut rng = crate::behavior_random::rng();
    let start = starts[rng.gen_range(0..starts.len())];
    let (mut x, mut y) = (start % GRID_WIDTH, start / GRID_WIDTH);
    for _ in 0..WALKER_STEPS {
        if has_adjacent_cluster(cells, x, y) {
            return Some((x, y));
        }
        let (dx, dy) = [(0, 1), (1, 0), (0, -1), (-1, 0)][rng.gen_range(0..4)];
        let (nx, ny) = (x.saturating_add_signed(dx), y.saturating_add_signed(dy));
        if nx < GRID_WIDTH && ny < GRID_HEIGHT && !cells[grid_index(nx, ny)] {
            (x, y) = (nx, ny);
        }
    }
    None
}

fn on_rim(x: usize, y: usize) -> bool {
    x == 0 || y == 0 || x == GRID_WIDTH - 1 || y == GRID_HEIGHT - 1
}

fn touches_rim(cells: &[bool]) -> bool {
    (0..TILE_COUNT).any(|index| cells[index] && on_rim(index % GRID_WIDTH, index / GRID_WIDTH))
}

#[cfg(test)]
mod tests;
