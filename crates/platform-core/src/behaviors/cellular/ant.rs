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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AntAgent {
    pub x: usize,
    pub y: usize,
    pub dir: u8,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AntState {
    pub ants: Vec<AntAgent>,
    pub cells: Vec<bool>,
    #[serde(rename = "triggerTypes")]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "maxAnts")]
    pub max_ants: usize,
    #[serde(rename = "autoSpawnInterval")]
    pub auto_spawn_interval: usize,
    #[serde(rename = "spawnStep")]
    pub spawn_step: usize,
    #[serde(rename = "tickCounter", default, skip_serializing, skip_deserializing)]
    pub tick_counter: usize,
}

impl BehaviorWorld for AntState {
    fn init(config: Value) -> Result<AntState, String> {
        Ok(from_value(&config))
    }

    fn on_input(state: AntState, input: DeviceInput, _context: &mut BehaviorContext) -> AntState {
        let previous = ant_cells_with_agents(&state);
        let mut next = state.clone();
        let ant = match input {
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "spawnAnt" =>
            {
                random_ant()
            }
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                AntAgent { x, y, dir: 0 }
            }
            _ => return state,
        };
        if next.ants.len() >= next.max_ants {
            next.ants.remove(0);
        }
        next.ants.push(ant);
        let cells = ant_cells_with_agents(&next);
        next.trigger_types = trigger_types_from_tiles(&previous, &cells);
        next
    }

    fn on_tick(state: AntState, _context: &mut BehaviorContext) -> AntState {
        let previous = ant_cells_with_agents(&state);
        let mut cells = state.cells.clone();
        let ants = state
            .ants
            .iter()
            .take(state.max_ants)
            .map(|ant| {
                let index = grid_index(ant.x, ant.y);
                let new_dir = if state.cells[index] {
                    (ant.dir + 3) % 4
                } else {
                    (ant.dir + 1) % 4
                };
                match new_dir {
                    0 => AntAgent {
                        x: ant.x,
                        y: (ant.y + GRID_HEIGHT - 1) % GRID_HEIGHT,
                        dir: new_dir,
                    },
                    1 => AntAgent {
                        x: (ant.x + 1) % GRID_WIDTH,
                        y: ant.y,
                        dir: new_dir,
                    },
                    2 => AntAgent {
                        x: ant.x,
                        y: (ant.y + 1) % GRID_HEIGHT,
                        dir: new_dir,
                    },
                    _ => AntAgent {
                        x: (ant.x + GRID_WIDTH - 1) % GRID_WIDTH,
                        y: ant.y,
                        dir: new_dir,
                    },
                }
            })
            .collect::<Vec<_>>();
        for ant in &state.ants {
            let index = grid_index(ant.x, ant.y);
            cells[index] = !cells[index];
        }
        let tick_counter = state.tick_counter.saturating_add(1);
        let mut ants = ants;
        if interval_due(
            state.tick_counter,
            state.auto_spawn_interval,
            state.spawn_step,
        ) && ants.len() < state.max_ants
        {
            ants.push(random_ant());
        }
        let mut next = AntState {
            ants,
            cells,
            tick_counter,
            ..state
        };
        next.trigger_types = trigger_types_from_tiles(&previous, &ant_cells_with_agents(&next));
        next
    }

    fn restore(data: Value) -> Result<AntState, String> {
        Ok(from_value(&data))
    }

    fn render_model(state: &AntState) -> BehaviorRenderModel {
        let cells = ant_cells_with_agents(state);
        BehaviorRenderModel {
            tiles: cells,
            palette: crate::BehaviorRenderPalette {
                active: crate::palette::BLACK,
                inactive: [80, 48, 24],
                stable: crate::palette::BLACK,
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: None,
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "maxAnts" => state.max_ants = number as usize,
            "autoSpawnInterval" => state.auto_spawn_interval = number as usize,
            "spawnStep" => state.spawn_step = number as usize,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("maxAnts", "Max Ants", 1, 100, 1),
            number_item("autoSpawnInterval", "Interval", 0, 20, 1),
            spawn_step_item("spawnStep", &[&["autoSpawnInterval"]]),
            action_item("spawnAnt", "Add Ant"),
            clear_grid_item(),
        ]
    }

    fn clear_grid(state: &mut Self) {
        let previous = ant_cells_with_agents(state);
        state.ants.clear();
        state.cells.fill(false);
        state.trigger_types = trigger_types_from_tiles(&previous, &state.cells);
    }

    fn step_in_cycle(state: &Self) -> Option<(usize, usize)> {
        Some((state.tick_counter, state.auto_spawn_interval))
    }

    fn stand_at(state: &mut Self, step: usize) {
        state.tick_counter = step;
    }
}

fn random_ant() -> AntAgent {
    let mut rng = crate::behavior_random::rng();
    AntAgent {
        x: rng.gen_range(0..GRID_WIDTH),
        y: rng.gen_range(0..GRID_HEIGHT),
        dir: rng.gen_range(0..4),
    }
}

fn ant_cells_with_agents(state: &AntState) -> Vec<bool> {
    let mut cells = state.cells.clone();
    for ant in &state.ants {
        cells[grid_index(ant.x, ant.y)] = true;
    }
    cells
}

fn from_value(data: &Value) -> AntState {
    let max_ants = number_field(data, "maxAnts", 50, 1, 100) as usize;
    let has_saved_world = data.get("ants").is_some() || data.get("cells").is_some();
    AntState {
        ants: if has_saved_world {
            normalize_ants(present_array_items(data, "ants"), max_ants)
        } else {
            vec![random_ant()]
        },
        cells: normalize_cells(present_array_items(data, "cells")),
        trigger_types: restore_trigger_values(present_array_items(data, "triggerTypes")),
        max_ants,
        auto_spawn_interval: number_field(data, "autoSpawnInterval", 16, 0, 20) as usize,
        spawn_step: number_field(data, "spawnStep", 5, 0, 63) as usize,
        tick_counter: 0,
    }
}

fn normalize_ants(ants: Option<&[Value]>, max_ants: usize) -> Vec<AntAgent> {
    ants.unwrap_or_default()
        .iter()
        .filter_map(|ant| {
            let object = ant.as_object()?;
            Some(AntAgent {
                x: coordinate(object.get("x"), GRID_WIDTH),
                y: coordinate(object.get("y"), GRID_HEIGHT),
                dir: direction(object.get("dir")),
            })
        })
        .take(max_ants)
        .collect()
}

fn normalize_cells(cells: Option<&[Value]>) -> Vec<bool> {
    let mut cells = cells
        .unwrap_or_default()
        .iter()
        .map(|cell| cell.as_bool().unwrap_or(false))
        .collect::<Vec<_>>();
    cells.resize(TILE_COUNT, false);
    cells
}

fn coordinate(value: Option<&Value>, size: usize) -> usize {
    value
        .and_then(Value::as_u64)
        .map(|value| (value % size as u64) as usize)
        .unwrap_or(0)
}

fn direction(value: Option<&Value>) -> u8 {
    value
        .and_then(Value::as_u64)
        .map(|value| (value % 4) as u8)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
