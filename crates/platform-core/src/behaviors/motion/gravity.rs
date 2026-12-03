use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behavior_random::tile_roll_pct;
use crate::behaviors::native_impl::config_items::{action_item, enum_item, number_item};
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::restore_trigger_types;
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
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

#[derive(Default, Deserialize)]
struct Config {
    tiles: Option<Vec<Value>>,
    age: Option<Vec<Value>>,
    #[serde(rename = "gravityDir")]
    gravity_dir: Option<String>,
    #[serde(rename = "triggerTypes")]
    trigger_types: Option<Vec<TileTriggerType>>,
    #[serde(rename = "spawnRatePct")]
    spawn_rate_pct: Option<Value>,
    #[serde(rename = "slideChancePct")]
    slide_chance_pct: Option<Value>,
    #[serde(rename = "settleAge")]
    settle_age: Option<Value>,
}

impl BehaviorWorld for GravityState {
    fn init(config: Value) -> Result<GravityState, String> {
        let mut state = from_config(config);
        state.trigger_types = triggers(&state.tiles, &state.tiles);
        Ok(state)
    }

    fn restore(data: Value) -> Result<GravityState, String> {
        let mut state = from_config(data);
        state.trigger_types = triggers(&state.tiles, &state.tiles);
        Ok(state)
    }

    fn save(state: &GravityState) -> Result<Value, String> {
        let mut state = state.clone();
        normalize(&mut state);
        serde_json::to_value(state).map_err(|error| error.to_string())
    }

    fn on_input(
        mut state: GravityState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> GravityState {
        normalize(&mut state);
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
                state.gravity_dir = next_dir(&state.gravity_dir).into()
            }
            _ => return state,
        }
        state.trigger_types = triggers(&previous, &state.tiles);
        state
    }

    fn on_tick(mut state: GravityState, _context: &mut BehaviorContext) -> GravityState {
        normalize(&mut state);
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
        }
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

fn from_config(config: Value) -> GravityState {
    let config: Config = serde_json::from_value(config).unwrap_or_default();
    let mut state = GravityState {
        tiles: norm_tiles(config.tiles.unwrap_or_default()),
        age: norm_age(config.age.unwrap_or_default()),
        gravity_dir: norm_dir(config.gravity_dir),
        tick_counter: 0,
        trigger_types: restore_trigger_types(config.trigger_types),
        spawn_rate_pct: num(config.spawn_rate_pct, 20, 100),
        slide_chance_pct: num(config.slide_chance_pct, 60, 100),
        settle_age: num(config.settle_age, 8, 32).max(1),
    };
    normalize(&mut state);
    state
}

fn normalize(state: &mut GravityState) {
    state.tiles = norm_tiles(state.tiles.iter().map(|tile| Value::from(*tile)).collect());
    state.age = norm_age(state.age.iter().map(|age| Value::from(*age)).collect());
    state.gravity_dir = norm_dir(Some(state.gravity_dir.clone()));
    state.trigger_types = restore_trigger_types(Some(state.trigger_types.clone()));
    state.spawn_rate_pct = state.spawn_rate_pct.min(100);
    state.slide_chance_pct = state.slide_chance_pct.min(100);
    state.settle_age = state.settle_age.clamp(1, 32);
    for i in 0..TILE_COUNT {
        if state.tiles[i] == EMPTY {
            state.age[i] = 0;
        }
    }
}

fn norm_tiles(values: Vec<Value>) -> Vec<u8> {
    let mut out = values
        .into_iter()
        .map(|v| u8::from(v.as_u64().unwrap_or(0) > 0))
        .collect::<Vec<_>>();
    out.resize(TILE_COUNT, EMPTY);
    out
}
fn norm_age(values: Vec<Value>) -> Vec<u8> {
    let mut out = values
        .into_iter()
        .map(|v| v.as_u64().unwrap_or(0).min(u8::MAX.into()) as u8)
        .collect::<Vec<_>>();
    out.resize(TILE_COUNT, 0);
    out
}
fn norm_dir(value: Option<String>) -> String {
    let value = value.unwrap_or_else(|| "down".into());
    if DIRS.contains(&value.as_str()) {
        value
    } else {
        "down".into()
    }
}
fn num(value: Option<Value>, default: u8, max: u8) -> u8 {
    value
        .and_then(|v| v.as_u64())
        .map(|v| v.min(max.into()) as u8)
        .unwrap_or(default)
}
fn next_dir(dir: &str) -> &'static str {
    match dir {
        "down" => "left",
        "left" => "up",
        "up" => "right",
        _ => "down",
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
fn offset(x: usize, y: usize, dx: isize, dy: isize) -> Option<usize> {
    let nx = x.checked_add_signed(dx)?;
    let ny = y.checked_add_signed(dy)?;
    (nx < GRID_WIDTH && ny < GRID_HEIGHT).then_some(grid_index(nx, ny))
}

fn destination(
    state: &GravityState,
    next: &[u8],
    x: usize,
    y: usize,
    index: usize,
) -> Option<usize> {
    let (gx, gy) = vector(&state.gravity_dir);
    if let Some(dest) = offset(x, y, gx, gy).filter(|dest| next[*dest] == EMPTY) {
        return Some(dest);
    }
    if tile_roll_pct(state.tick_counter, index, 7) >= u32::from(state.slide_chance_pct) {
        return None;
    }
    let sides = side_vectors(&state.gravity_dir);
    let first = ((state.tick_counter + index as u64) & 1) as usize;
    for side in [sides[first], sides[1 - first]] {
        if let Some(dest) =
            offset(x, y, gx + side.0, gy + side.1).filter(|dest| next[*dest] == EMPTY)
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
    (0..TILE_COUNT)
        .map(|i| match (prev[i], next[i]) {
            (EMPTY, SAND) => TileTriggerType::Activate,
            (SAND, EMPTY) => TileTriggerType::Deactivate,
            (SAND, SAND) => TileTriggerType::Stable,
            _ => TileTriggerType::None,
        })
        .collect()
}

#[cfg(test)]
mod tests;
