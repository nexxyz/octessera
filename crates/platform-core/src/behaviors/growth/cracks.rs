use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behavior_random::tile_hash as hash;
use crate::behaviors::native_impl::config_items::{action_item, number_item};
use crate::behaviors::native_impl::grid_transitions::activate_tiles;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::restore_trigger_types;
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const CLEAR: u8 = 0;
const STRESS: u8 = 1;
const CRACK: u8 = 2;
const TIP: u8 = 3;
const STRESS_VISIBLE: u8 = 64;
/// How often stress eases on a tile, in percent per tick; under a Stress below 20 it eases less
/// (at Stress 1 and 2 never), so new stress outweighs relief and haze builds at every Stress above
/// 0, if slowly.
const RELIEF_PCT: u8 = 8;
/// A hazy tile breaks with a chance of its stress above the haze level in this many.
const BREAK_ODDS: u64 = 2048;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CracksState {
    pub tiles: Vec<u8>,
    pub stress: Vec<u8>,
    #[serde(rename = "pendingShatter")]
    pub pending_shatter: bool,
    #[serde(rename = "tickCounter", skip_serializing, skip_deserializing)]
    pub tick_counter: u64,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "stressPct")]
    pub stress_pct: u8,
    #[serde(rename = "branchPct")]
    pub branch_pct: u8,
    #[serde(rename = "propagationPct")]
    pub propagation_pct: u8,
    #[serde(rename = "shatterThreshold")]
    pub shatter_threshold: u8,
}

#[derive(Default, Deserialize)]
struct Config {
    tiles: Option<Vec<Value>>,
    stress: Option<Vec<Value>>,
    #[serde(rename = "pendingShatter")]
    pending_shatter: Option<Value>,
    #[serde(rename = "triggerTypes")]
    trigger_types: Option<Vec<TileTriggerType>>,
    #[serde(rename = "stressPct")]
    stress_pct: Option<Value>,
    #[serde(rename = "branchPct")]
    branch_pct: Option<Value>,
    #[serde(rename = "propagationPct")]
    propagation_pct: Option<Value>,
    #[serde(rename = "shatterThreshold")]
    shatter_threshold: Option<Value>,
}

impl BehaviorWorld for CracksState {
    fn init(config: Value) -> Result<CracksState, String> {
        let seed_default =
            matches!(&config, Value::Null) || config.as_object().is_some_and(|o| o.is_empty());
        let mut s = from_config(config);
        if seed_default && visible_tiles(&s.tiles, &s.stress).iter().all(|tile| !*tile) {
            impact(&mut s, GRID_WIDTH / 2, GRID_HEIGHT / 2);
        }
        s.trigger_types = triggers(&s.tiles, &s.stress, &s.tiles, &s.stress, &[]);
        Ok(s)
    }

    fn restore(data: Value) -> Result<CracksState, String> {
        let mut s = from_config(data);
        s.trigger_types = triggers(&s.tiles, &s.stress, &s.tiles, &s.stress, &[]);
        Ok(s)
    }

    fn save(state: &CracksState) -> Result<Value, String> {
        let mut s = state.clone();
        normalize(&mut s);
        serde_json::to_value(s).map_err(|e| e.to_string())
    }

    fn on_input(
        mut state: CracksState,
        input: DeviceInput,
        _: &mut BehaviorContext,
    ) -> CracksState {
        normalize(&mut state);
        let pc = state.tiles.clone();
        let ps = state.stress.clone();
        let forced = match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                impact(&mut state, x, y)
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "impact" =>
            {
                impact(&mut state, GRID_WIDTH / 2, GRID_HEIGHT / 2)
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "replacePane" =>
            {
                replace(&mut state);
                vec![]
            }
            _ => return state,
        };
        state.trigger_types = triggers(&pc, &ps, &state.tiles, &state.stress, &forced);
        state
    }

    fn on_tick(mut state: CracksState, _: &mut BehaviorContext) -> CracksState {
        normalize(&mut state);
        let pc = state.tiles.clone();
        let ps = state.stress.clone();
        let mut forced = Vec::new();
        if state.pending_shatter {
            dissolve_pane(&mut state);
            state.pending_shatter = visible_tiles(&state.tiles, &state.stress)
                .iter()
                .any(|v| *v);
            if !state.pending_shatter {
                impact(&mut state, GRID_WIDTH / 2, GRID_HEIGHT / 2);
            }
            state.trigger_types = triggers(&pc, &ps, &state.tiles, &state.stress, &[]);
            return state;
        }
        let tips = (0..TILE_COUNT)
            .filter(|i| state.tiles[*i] == TIP)
            .collect::<Vec<_>>();
        for tip in tips {
            if hash(state.tick_counter, tip) % 100 >= u64::from(state.propagation_pct) {
                continue;
            }
            let Some(dest) = best_neighbor(&state, tip, &[]) else {
                state.tiles[tip] = CRACK;
                continue;
            };
            state.tiles[tip] = CRACK;
            state.tiles[dest] = TIP;
            state.stress[dest] = 0;
            forced.push(dest);
            if hash(state.tick_counter + 1, tip) % 100 < u64::from(state.branch_pct) {
                if let Some(b) = best_neighbor(&state, tip, &[dest]) {
                    state.tiles[b] = TIP;
                    state.stress[b] = 0;
                    forced.push(b);
                }
            }
        }
        if !state.tiles.contains(&TIP) {
            let start = state.tick_counter as usize % TILE_COUNT;
            let unbroken = (start..start + TILE_COUNT)
                .map(|i| i % TILE_COUNT)
                .find(|i| state.tiles[*i] <= STRESS);
            if let Some(i) = unbroken {
                forced.extend(impact(&mut state, i % GRID_WIDTH, i / GRID_WIDTH));
            }
        }
        let relief_pct = match state.stress_pct {
            0 => RELIEF_PCT,
            stress_pct => (stress_pct * 2 / 5).min(RELIEF_PCT),
        };
        for i in 0..TILE_COUNT {
            if state.tiles[i] <= STRESS
                && hash(state.tick_counter, i) % 100 < u64::from(state.stress_pct)
            {
                state.stress[i] = state.stress[i].saturating_add(8);
                if state.tiles[i] == CLEAR && state.stress[i] >= STRESS_VISIBLE {
                    state.tiles[i] = STRESS;
                }
            }
            if state.tiles[i] <= STRESS
                && state.stress[i] > 0
                && hash(state.tick_counter + 7, i) % 100 < u64::from(relief_pct)
            {
                state.stress[i] = state.stress[i].saturating_sub(16);
                if state.stress[i] < STRESS_VISIBLE && state.tiles[i] == STRESS {
                    state.tiles[i] = CLEAR;
                }
            }
            if state.tiles[i] == STRESS
                && hash(state.tick_counter + 13, i) % BREAK_ODDS
                    < u64::from(state.stress[i].saturating_sub(STRESS_VISIBLE))
            {
                state.tiles[i] = TIP;
                state.stress[i] = 0;
                forced.push(i);
            }
        }
        let cracks = crack_count(&state);
        let threshold = usize::from(state.shatter_threshold);
        if cracks >= threshold || cracks * 4 >= threshold * 3 && connects_edges(&state) {
            state.pending_shatter = true;
        }
        state.tick_counter = state.tick_counter.wrapping_add(1);
        state.trigger_types = triggers(&pc, &ps, &state.tiles, &state.stress, &forced);
        state
    }

    fn render_model(state: &CracksState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: visible_tiles(&state.tiles, &state.stress),
            palette: crate::BehaviorRenderPalette {
                active: [255, 245, 210],
                inactive: crate::palette::BLACK,
                stable: [120, 160, 180],
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
        }
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("stressPct", "Stress", 0, 100, 1),
            number_item("branchPct", "Branch", 0, 100, 1),
            number_item("propagationPct", "Propagation", 0, 100, 1),
            number_item("shatterThreshold", "Shatter Threshold", 1, 64, 1),
            action_item("impact", "Impact"),
            action_item("replacePane", "Replace Pane"),
        ]
    }

    fn reset_transport_phase(state: &mut Self) {
        state.tick_counter = 0;
    }
}

fn from_config(v: Value) -> CracksState {
    let c: Config = serde_json::from_value(v).unwrap_or_default();
    let mut s = CracksState {
        tiles: norm_tiles(c.tiles.unwrap_or_default()),
        stress: norm_u8(c.stress.unwrap_or_default()),
        pending_shatter: c
            .pending_shatter
            .and_then(|value| value.as_bool())
            .unwrap_or(false),
        tick_counter: 0,
        trigger_types: restore_trigger_types(c.trigger_types),
        stress_pct: num(c.stress_pct, 20, 100),
        branch_pct: num(c.branch_pct, 18, 100),
        propagation_pct: num(c.propagation_pct, 100, 100),
        shatter_threshold: num(c.shatter_threshold, 24, 64).max(1),
    };
    normalize(&mut s);
    s
}
fn normalize(s: &mut CracksState) {
    s.tiles = norm_tiles(s.tiles.iter().map(|v| Value::from(*v)).collect());
    s.stress = norm_u8(s.stress.iter().map(|v| Value::from(*v)).collect());
    s.trigger_types = restore_trigger_types(Some(s.trigger_types.clone()));
    s.stress_pct = s.stress_pct.min(100);
    s.branch_pct = s.branch_pct.min(100);
    s.propagation_pct = s.propagation_pct.min(100);
    s.shatter_threshold = s.shatter_threshold.clamp(1, 64)
}
fn norm_tiles(v: Vec<Value>) -> Vec<u8> {
    let mut o = v
        .into_iter()
        .map(|v| v.as_u64().unwrap_or(0).min(3) as u8)
        .collect::<Vec<_>>();
    o.resize(TILE_COUNT, CLEAR);
    o
}
fn norm_u8(v: Vec<Value>) -> Vec<u8> {
    let mut o = v
        .into_iter()
        .map(|v| v.as_u64().unwrap_or(0).min(255) as u8)
        .collect::<Vec<_>>();
    o.resize(TILE_COUNT, 0);
    o
}
fn num(v: Option<Value>, d: u8, max: u8) -> u8 {
    v.and_then(|v| v.as_u64())
        .map(|v| v.min(max.into()) as u8)
        .unwrap_or(d)
}
fn impact(s: &mut CracksState, x: usize, y: usize) -> Vec<usize> {
    let idx = grid_index(x, y);
    s.tiles[idx] = TIP;
    for dy in -1..=1 {
        for dx in -1..=1 {
            if let (Some(nx), Some(ny)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) {
                if nx < GRID_WIDTH && ny < GRID_HEIGHT {
                    s.stress[grid_index(nx, ny)] = s.stress[grid_index(nx, ny)].saturating_add(96);
                }
            }
        }
    }
    vec![idx]
}
fn replace(s: &mut CracksState) {
    s.tiles.fill(CLEAR);
    s.stress.fill(0)
}
/// Clears a scattered share of the pane each tick, and all of it within four ticks.
fn dissolve_pane(s: &mut CracksState) {
    for i in 0..TILE_COUNT {
        if hash(s.tick_counter / 4, i) % 4 <= s.tick_counter % 4 {
            s.tiles[i] = CLEAR;
            s.stress[i] = 0;
        } else if s.tiles[i] <= STRESS {
            s.stress[i] = s.stress[i].saturating_sub(64);
            if s.stress[i] < STRESS_VISIBLE {
                s.tiles[i] = CLEAR;
            }
        }
    }
    s.tick_counter = s.tick_counter.wrapping_add(1);
}
fn visible_tiles(c: &[u8], st: &[u8]) -> Vec<bool> {
    (0..TILE_COUNT)
        .map(|i| c[i] == CRACK || c[i] == TIP || st[i] >= STRESS_VISIBLE)
        .collect()
}
fn triggers(pc: &[u8], ps: &[u8], nc: &[u8], ns: &[u8], forced: &[usize]) -> Vec<TileTriggerType> {
    let pv = visible_tiles(pc, ps);
    let nv = visible_tiles(nc, ns);
    let mut t = (0..TILE_COUNT)
        .map(|i| {
            if pv[i] && !nv[i] {
                TileTriggerType::Deactivate
            } else if !pv[i] && nv[i] && (nc[i] == CRACK || nc[i] == TIP) {
                TileTriggerType::Activate
            } else if nv[i] {
                TileTriggerType::Stable
            } else {
                TileTriggerType::None
            }
        })
        .collect::<Vec<_>>();
    activate_tiles(&mut t, forced);
    t
}
fn neighbors(i: usize) -> Vec<usize> {
    let x = i % GRID_WIDTH;
    let y = i / GRID_WIDTH;
    [
        (0, 1),
        (1, 0),
        (0, -1),
        (-1, 0),
        (1, 1),
        (1, -1),
        (-1, -1),
        (-1, 1),
    ]
    .into_iter()
    .filter_map(|(dx, dy)| {
        let nx = x.checked_add_signed(dx)?;
        let ny = y.checked_add_signed(dy)?;
        (nx < GRID_WIDTH && ny < GRID_HEIGHT).then_some(grid_index(nx, ny))
    })
    .collect()
}
fn best_neighbor(s: &CracksState, i: usize, skip: &[usize]) -> Option<usize> {
    let mut best = None;
    let mut best_stress = 0;
    for neighbor in neighbors(i)
        .into_iter()
        .filter(|n| !skip.contains(n) && s.tiles[*n] <= STRESS)
    {
        if best.is_none() || s.stress[neighbor] > best_stress {
            best = Some(neighbor);
            best_stress = s.stress[neighbor];
        }
    }
    best
}
fn crack_count(s: &CracksState) -> usize {
    s.tiles
        .iter()
        .filter(|c| **c == CRACK || **c == TIP)
        .count()
}
fn connects_edges(s: &CracksState) -> bool {
    let mut visited = [false; TILE_COUNT];
    for start in 0..TILE_COUNT {
        if visited[start] || s.tiles[start] < CRACK {
            continue;
        }
        let mut stack = vec![start];
        visited[start] = true;
        let mut top = false;
        let mut bottom = false;
        let mut left = false;
        let mut right = false;
        while let Some(index) = stack.pop() {
            let x = index % GRID_WIDTH;
            let y = index / GRID_WIDTH;
            top |= y == GRID_HEIGHT - 1;
            bottom |= y == 0;
            left |= x == 0;
            right |= x == GRID_WIDTH - 1;
            for neighbor in neighbors(index) {
                if !visited[neighbor] && s.tiles[neighbor] >= CRACK {
                    visited[neighbor] = true;
                    stack.push(neighbor);
                }
            }
        }
        if (top && bottom) || (left && right) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests;
