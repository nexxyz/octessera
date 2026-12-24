use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behaviors::native_impl::config_items::{action_item, number_item};
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::{
    number_field, present_array_items, restore_trigger_types,
};
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const EMPTY: u8 = 0;
const TREE: u8 = 1;
const BURNING: u8 = 2;
/// A forest with fewer empty tiles than this and no fire catches fire on its own, so it never
/// fills and rests.
const FULL_FOREST_GAPS: usize = 4;

/// The odds in thousandths a tree beside a fire catches. Below about 29 % fire burns out before it
/// clears a gap on some streams and the forest stays full, so Spread Chance 1 starts at 29 %, 60 is
/// 70 % and 100 still always catches, each step a little more.
fn spread_odds(pct: u8) -> u32 {
    match u32::from(pct) {
        0 => 0,
        pct @ 1..=60 => 290 + (pct - 1) * 410 / 59,
        pct => 700 + (pct - 60) * 300 / 40,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForestFireState {
    pub cells: Vec<u8>,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "treeDensityPct")]
    pub tree_density_pct: u8,
    #[serde(rename = "growChancePct")]
    pub grow_chance_pct: u8,
    #[serde(rename = "spreadChancePct")]
    pub spread_chance_pct: u8,
    #[serde(rename = "reseedThresholdPct")]
    pub reseed_threshold_pct: u8,
    #[serde(rename = "lightningChancePerThousand")]
    pub lightning_chance_per_thousand: u8,
}

impl BehaviorWorld for ForestFireState {
    fn init(config: Value) -> Result<ForestFireState, String> {
        let (mut state, has_cells) = state_from_config(&config);
        if !has_cells {
            reseed_if_needed(&mut state);
        }
        normalize_current_triggers(&mut state);
        Ok(state)
    }

    fn restore(data: Value) -> Result<ForestFireState, String> {
        let (mut state, has_cells) = state_from_config(&data);
        if !has_cells {
            reseed_if_needed(&mut state);
        }
        normalize_current_triggers(&mut state);
        Ok(state)
    }

    fn on_input(
        state: ForestFireState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> ForestFireState {
        match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                ignite_at(state, x, y)
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "igniteRandom" =>
            {
                let mut rng = crate::behavior_random::rng();
                ignite_at(
                    state,
                    rng.gen_range(0..GRID_WIDTH),
                    rng.gen_range(0..GRID_HEIGHT),
                )
            }
            _ => state,
        }
    }

    fn on_tick(state: ForestFireState, _context: &mut BehaviorContext) -> ForestFireState {
        let mut rng = crate::behavior_random::rng();
        let mut cells = vec![EMPTY; TILE_COUNT];
        let mut trigger_types = vec![TileTriggerType::None; TILE_COUNT];

        for y in 0..GRID_HEIGHT {
            for x in 0..GRID_WIDTH {
                let index = grid_index(x, y);
                let previous = state.cells[index];
                let next = match previous {
                    BURNING => EMPTY,
                    TREE => {
                        let catches = burning_neighbors(&state.cells, x, y) > 0
                            && rng.gen_range(0..1000_u32) < spread_odds(state.spread_chance_pct);
                        let lightning =
                            rng.gen_range(0..1000) < u16::from(state.lightning_chance_per_thousand);
                        if catches || lightning {
                            BURNING
                        } else {
                            TREE
                        }
                    }
                    _ => {
                        if rng.gen_range(0..100) < state.grow_chance_pct {
                            TREE
                        } else {
                            EMPTY
                        }
                    }
                };
                cells[index] = next;
                trigger_types[index] = trigger_for(previous, next);
            }
        }
        if cells.iter().filter(|cell| **cell == EMPTY).count() < FULL_FOREST_GAPS
            && !cells.contains(&BURNING)
        {
            let trees = cells.iter().filter(|cell| **cell == TREE).count();
            let pick = rng.gen_range(0..trees);
            let index = (0..TILE_COUNT)
                .filter(|index| cells[*index] == TREE)
                .nth(pick)
                .unwrap();
            cells[index] = BURNING;
            trigger_types[index] = trigger_for(state.cells[index], BURNING);
        }

        let mut next = ForestFireState {
            cells,
            trigger_types,
            ..state
        };
        let before_reseed = next.cells.clone();
        reseed_if_needed(&mut next);
        for (index, trigger) in next.trigger_types.iter_mut().enumerate() {
            if next.cells[index] != before_reseed[index] && *trigger != TileTriggerType::Deactivate
            {
                *trigger = trigger_for(before_reseed[index], next.cells[index]);
            }
        }
        next
    }

    fn render_model(state: &ForestFireState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: state.cells.iter().map(|cell| *cell != EMPTY).collect(),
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
            "treeDensityPct" => state.tree_density_pct = number as u8,
            "growChancePct" => state.grow_chance_pct = number as u8,
            "spreadChancePct" => state.spread_chance_pct = number as u8,
            "reseedThresholdPct" => state.reseed_threshold_pct = number as u8,
            "lightningChancePerThousand" => state.lightning_chance_per_thousand = number as u8,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("treeDensityPct", "Tree Density", 0, 100, 1),
            number_item("growChancePct", "Grow Chance", 0, 100, 1),
            number_item("spreadChancePct", "Spread Chance", 0, 100, 1),
            number_item("reseedThresholdPct", "Reseed Thresh.", 0, 100, 1),
            number_item("lightningChancePerThousand", "Lightning", 0, 20, 1),
            action_item("igniteRandom", "Ignite Random"),
        ]
    }
}

fn state_from_config(config: &Value) -> (ForestFireState, bool) {
    let has_cells = present_array_items(config, "cells").is_some();
    let state = ForestFireState {
        cells: normalize_cells(present_array_items(config, "cells").unwrap_or_default()),
        trigger_types: restore_trigger_types(None),
        tree_density_pct: number_field(config, "treeDensityPct", 34, 0, 100) as u8,
        grow_chance_pct: number_field(config, "growChancePct", 5, 0, 100) as u8,
        spread_chance_pct: number_field(config, "spreadChancePct", 60, 0, 100) as u8,
        reseed_threshold_pct: number_field(config, "reseedThresholdPct", 10, 0, 100) as u8,
        lightning_chance_per_thousand: number_field(config, "lightningChancePerThousand", 1, 0, 20)
            as u8,
    };
    (state, has_cells)
}

fn normalize_cells(cells: &[Value]) -> Vec<u8> {
    let mut cells = cells
        .iter()
        .map(|cell| {
            cell.as_u64()
                .unwrap_or(u64::from(EMPTY))
                .min(u64::from(BURNING)) as u8
        })
        .collect::<Vec<_>>();
    cells.resize(TILE_COUNT, EMPTY);
    cells
}

fn burning_neighbors(cells: &[u8], x: usize, y: usize) -> usize {
    let mut count = 0;
    let min_y = y.saturating_sub(1);
    let max_y = (y + 1).min(GRID_HEIGHT - 1);
    let min_x = x.saturating_sub(1);
    let max_x = (x + 1).min(GRID_WIDTH - 1);
    for ny in min_y..=max_y {
        for nx in min_x..=max_x {
            if (nx != x || ny != y) && cells[grid_index(nx, ny)] == BURNING {
                count += 1;
            }
        }
    }
    count
}

fn ignite_at(mut state: ForestFireState, x: usize, y: usize) -> ForestFireState {
    let previous = state.cells.clone();
    let index = grid_index(x, y);
    state.cells[index] = BURNING;
    state.trigger_types = triggers_from_forest_cells(&previous, &state.cells);
    state
}

fn trigger_for(previous: u8, next: u8) -> TileTriggerType {
    match (previous, next) {
        (_, TREE) => TileTriggerType::Stable,
        (BURNING, BURNING) => TileTriggerType::None,
        (_, BURNING) => TileTriggerType::Activate,
        (TREE | BURNING, EMPTY) => TileTriggerType::Deactivate,
        _ => TileTriggerType::None,
    }
}

fn reseed_if_needed(state: &mut ForestFireState) {
    let mut live = state.cells.iter().filter(|cell| **cell != EMPTY).count();
    let target = (TILE_COUNT * state.tree_density_pct as usize / 100).max(1);
    let threshold = match state.reseed_threshold_pct {
        0 => 0,
        pct => 40 + usize::from(pct) * 60 / 100,
    };
    let hundredths = target * threshold;
    let mut rng = crate::behavior_random::rng();
    let floor = hundredths / 100 + usize::from(rng.gen_range(0..100) < hundredths % 100);
    if live >= floor {
        return;
    }
    let mut empty = state
        .cells
        .iter()
        .enumerate()
        .filter_map(|(index, cell)| (*cell == EMPTY).then_some(index))
        .collect::<Vec<_>>();
    while live < target && !empty.is_empty() {
        let position = rng.gen_range(0..empty.len());
        let index = empty.swap_remove(position);
        state.cells[index] = TREE;
        live += 1;
    }
}

fn normalize_current_triggers(state: &mut ForestFireState) {
    state.trigger_types = state
        .cells
        .iter()
        .map(|cell| match *cell {
            BURNING => TileTriggerType::Activate,
            TREE => TileTriggerType::Stable,
            _ => TileTriggerType::None,
        })
        .collect();
}

fn triggers_from_forest_cells(previous: &[u8], next: &[u8]) -> Vec<TileTriggerType> {
    (0..TILE_COUNT)
        .map(|index| trigger_for(*previous.get(index).unwrap_or(&EMPTY), next[index]))
        .collect()
}

#[cfg(test)]
mod tests;
