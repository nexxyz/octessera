use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behavior_random::tile_roll_pct;
use crate::behaviors::native_impl::config_items::{action_item, enum_item, number_item};
use crate::behaviors::native_impl::grid_transitions::lit_trigger_types;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::{array_items, capped_field, text_field};
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, offset_tile, GRID_HEIGHT, GRID_WIDTH};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const EMPTY: u8 = 0;
const SAND: u8 = 1;
const DIRS: &[&str] = &["down", "left", "up", "right"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GravityState {
    pub tiles: Vec<u8>,
    pub age: Vec<u8>,
    #[serde(rename = "gravityDir")]
    pub gravity_dir: String,
    #[serde(rename = "tickCounter", skip_serializing, skip_deserializing)]
    pub tick_counter: u64,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "spawnRatePct")]
    pub spawn_rate_pct: u8,
    #[serde(rename = "slideChancePct")]
    pub slide_chance_pct: u8,
    #[serde(rename = "settleAge")]
    pub settle_age: u8,
}

impl BehaviorWorld for GravityState {
    fn init(config: Value) -> Result<GravityState, String> {
        let mut state = from_config(&config);
        state.trigger_types = triggers(&state.tiles, &state.tiles);
        Ok(state)
    }

    fn restore(data: Value) -> Result<GravityState, String> {
        let mut state = from_config(&data);
        state.trigger_types = triggers(&state.tiles, &state.tiles);
        Ok(state)
    }

    fn on_input(
        mut state: GravityState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> GravityState {
        let previous = state.tiles.clone();
        match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let i = grid_index(x, y);
                state.tiles[i] = if state.tiles[i] == SAND { EMPTY } else { SAND };
                state.age[i] = 0;
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "dropSand" =>
            {
                spawn_edge(&mut state, true)
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "clearBottom" =>
            {
                clear_bottom(&mut state)
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "invertGravity" =>
            {
                state.gravity_dir = opposite_dir(&state.gravity_dir).into()
            }
            _ => return state,
        }
        state.trigger_types = triggers(&previous, &state.tiles);
        state
    }

    fn on_tick(mut state: GravityState, _context: &mut BehaviorContext) -> GravityState {
        let previous = state.tiles.clone();
        let mut next = state.tiles.clone();
        let mut age = state.age.clone();
        let mut vacated = vec![false; TILE_COUNT];
        let mut moved = false;
        for i in scan_order(&state.gravity_dir) {
            if state.tiles[i] != SAND || next[i] != SAND {
                continue;
            }
            let x = i % GRID_WIDTH;
            let y = i / GRID_WIDTH;
            if let Some(dest) = destination(&state, &next, x, y, i) {
                next[i] = EMPTY;
                moved = true;
                age[i] = 0;
                vacated[i] = true;
                next[dest] = SAND;
                age[dest] = 0;
            } else {
                age[i] = age[i].saturating_add(1).min(state.settle_age);
            }
        }
        state.tiles = next;
        state.age = age;
        spawn_edge_skipping(&mut state, false, &vacated);
        if moved {
            drain_settled_edge(&mut state);
        } else {
            drain_settled_tile(&mut state);
        }
        state.tick_counter = state.tick_counter.wrapping_add(1);
        state.trigger_types = triggers(&previous, &state.tiles);
        state
    }

    fn render_model(state: &GravityState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: state.tiles.iter().map(|tile| *tile == SAND).collect(),
            palette: crate::BehaviorRenderPalette {
                active: [255, 220, 120],
                inactive: crate::palette::BLACK,
                stable: [180, 140, 60],
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: None,
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "spawnRatePct" => state.spawn_rate_pct = number as u8,
            "slideChancePct" => state.slide_chance_pct = number as u8,
            "settleAge" => state.settle_age = number as u8,
            "gravityDir" => state.gravity_dir = value.as_str().unwrap_or_default().into(),
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("spawnRatePct", "Spawn Rate", 0, 100, 1),
            number_item("slideChancePct", "Slide Chance", 0, 100, 1),
            number_item("settleAge", "Settle Age", 1, 32, 1),
            enum_item("gravityDir", "Gravity Dir", DIRS),
            action_item("dropSand", "Drop Sand"),
            action_item("clearBottom", "Clear Bottom"),
            action_item("invertGravity", "Invert Gravity"),
        ]
    }

    fn reset_transport_phase(state: &mut Self) {
        state.tick_counter = 0;
    }
}

fn from_config(config: &Value) -> GravityState {
    let mut state = GravityState {
        tiles: norm_tiles(array_items(config, "tiles").unwrap_or_default()),
        age: norm_age(array_items(config, "age").unwrap_or_default()),
        gravity_dir: norm_dir(text_field(config, "gravityDir")),
        tick_counter: 0,
        trigger_types: Vec::new(),
        spawn_rate_pct: capped_field(config, "spawnRatePct", 20, 100),
        slide_chance_pct: capped_field(config, "slideChancePct", 60, 100),
        settle_age: capped_field(config, "settleAge", 8, 32).max(1),
    };
    for i in 0..TILE_COUNT {
        if state.tiles[i] == EMPTY {
            state.age[i] = 0;
        }
    }
    state
}

fn norm_tiles(values: &[Value]) -> Vec<u8> {
    let mut out = values
        .iter()
        .map(|v| u8::from(v.as_u64().unwrap_or(0) > 0))
        .collect::<Vec<_>>();
    out.resize(TILE_COUNT, EMPTY);
    out
}
fn norm_age(values: &[Value]) -> Vec<u8> {
    let mut out = values
        .iter()
        .map(|v| v.as_u64().unwrap_or(0).min(u8::MAX.into()) as u8)
        .collect::<Vec<_>>();
    out.resize(TILE_COUNT, 0);
    out
}
fn norm_dir(value: Option<&str>) -> String {
    match value {
        Some(dir) if DIRS.contains(&dir) => dir.into(),
        _ => "down".into(),
    }
}

fn opposite_dir(dir: &str) -> &'static str {
    match dir {
        "down" => "up",
        "up" => "down",
        "left" => "right",
        _ => "left",
    }
}
fn vector(dir: &str) -> (isize, isize) {
    match dir {
        "left" => (-1, 0),
        "up" => (0, 1),
        "right" => (1, 0),
        _ => (0, -1),
    }
}
fn side_vectors(dir: &str) -> [(isize, isize); 2] {
    match dir {
        "left" | "right" => [(0, 1), (0, -1)],
        _ => [(-1, 0), (1, 0)],
    }
}
fn destination(
    state: &GravityState,
    next: &[u8],
    x: usize,
    y: usize,
    index: usize,
) -> Option<usize> {
    let (gx, gy) = vector(&state.gravity_dir);
    if let Some(dest) = offset_tile(x, y, gx, gy).filter(|dest| next[*dest] == EMPTY) {
        return Some(dest);
    }
    if tile_roll_pct(state.tick_counter, index, 7) >= u32::from(state.slide_chance_pct) {
        return None;
    }
    let sides = side_vectors(&state.gravity_dir);
    let first = ((state.tick_counter + index as u64) & 1) as usize;
    for side in [sides[first], sides[1 - first]] {
        if let Some(dest) =
            offset_tile(x, y, gx + side.0, gy + side.1).filter(|dest| next[*dest] == EMPTY)
        {
            return Some(dest);
        }
    }
    None
}

fn scan_order(dir: &str) -> Vec<usize> {
    let mut out = Vec::with_capacity(TILE_COUNT);
    let ys: Vec<usize> = if dir == "down" {
        (0..GRID_HEIGHT).collect()
    } else {
        (0..GRID_HEIGHT).rev().collect()
    };
    let xs: Vec<usize> = if dir == "left" {
        (0..GRID_WIDTH).collect()
    } else {
        (0..GRID_WIDTH).rev().collect()
    };
    for y in ys {
        for x in xs.iter().copied() {
            out.push(grid_index(x, y));
        }
    }
    out
}

fn spawn_edge(state: &mut GravityState, force: bool) {
    spawn_edge_skipping(state, force, &[]);
}

fn spawn_edge_skipping(state: &mut GravityState, force: bool, skip: &[bool]) {
    let filled = state.tiles.iter().filter(|tile| **tile == SAND).count();
    if !force && filled >= TILE_COUNT * 3 / 4 {
        return;
    }
    for index in source_edge(&state.gravity_dir) {
        if !skip.get(index).copied().unwrap_or(false)
            && state.tiles[index] == EMPTY
            && (force
                || tile_roll_pct(state.tick_counter, index, 13) < u32::from(state.spawn_rate_pct))
        {
            state.tiles[index] = SAND;
            state.age[index] = 0;
        }
    }
}

fn clear_bottom(state: &mut GravityState) {
    for index in dest_edge(&state.gravity_dir) {
        state.tiles[index] = EMPTY;
        state.age[index] = 0;
    }
}
fn drain_settled_edge(state: &mut GravityState) {
    let filled = state.tiles.iter().filter(|tile| **tile == SAND).count();
    if filled <= TILE_COUNT / 2 {
        return;
    }
    for index in dest_edge(&state.gravity_dir) {
        if state.tiles[index] == SAND
            && state.age[index] >= state.settle_age
            && tile_roll_pct(state.tick_counter, index, 31) < u32::from(state.spawn_rate_pct)
        {
            state.tiles[index] = EMPTY;
            state.age[index] = 0;
        }
    }
}
fn drain_settled_tile(state: &mut GravityState) {
    let start = (state.tick_counter as usize * 7) % TILE_COUNT;
    for offset in 0..TILE_COUNT {
        let index = (start + offset) % TILE_COUNT;
        if state.tiles[index] == SAND && state.age[index] >= state.settle_age {
            state.tiles[index] = EMPTY;
            state.age[index] = 0;
            return;
        }
    }
}
fn source_edge(dir: &str) -> Vec<usize> {
    match dir {
        "down" => (0..GRID_WIDTH)
            .map(|x| grid_index(x, GRID_HEIGHT - 1))
            .collect(),
        "up" => (0..GRID_WIDTH).map(|x| grid_index(x, 0)).collect(),
        "left" => (0..GRID_HEIGHT)
            .map(|y| grid_index(GRID_WIDTH - 1, y))
            .collect(),
        _ => (0..GRID_HEIGHT).map(|y| grid_index(0, y)).collect(),
    }
}
fn dest_edge(dir: &str) -> Vec<usize> {
    match dir {
        "down" => (0..GRID_WIDTH).map(|x| grid_index(x, 0)).collect(),
        "up" => (0..GRID_WIDTH)
            .map(|x| grid_index(x, GRID_HEIGHT - 1))
            .collect(),
        "left" => (0..GRID_HEIGHT).map(|y| grid_index(0, y)).collect(),
        _ => (0..GRID_HEIGHT)
            .map(|y| grid_index(GRID_WIDTH - 1, y))
            .collect(),
    }
}
fn triggers(prev: &[u8], next: &[u8]) -> Vec<TileTriggerType> {
    lit_trigger_types(prev, next, |tile| tile == SAND)
}

#[cfg(test)]
mod tests;
