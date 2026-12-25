use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behavior_random::tile_hash as hash;
use crate::behaviors::native_impl::config_items::{action_item, number_item};
use crate::behaviors::native_impl::grid_transitions::activate_tiles;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::{array_items, capped_field, field};
use crate::behaviors::native_impl::tile_strength::{default_intensities, strength_intensity};
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, offset_tile, surrounding_tiles, GRID_HEIGHT, GRID_WIDTH};
use crate::DEFAULT_TILE_INTENSITY;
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
/// The stress a tile plays loudest at when it breaks, and what even an unstressed one adds.
const FULL_STRESS: f32 = 128.0;
const BRITTLENESS: f32 = 64.0;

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
    /// How hard each broken tile gave way, by the stress it broke under.
    #[serde(skip, default = "default_intensities")]
    pub intensities: [u8; TILE_COUNT],
    #[serde(rename = "stressPct")]
    pub stress_pct: u8,
    #[serde(rename = "branchPct")]
    pub branch_pct: u8,
    #[serde(rename = "propagationPct")]
    pub propagation_pct: u8,
    #[serde(rename = "shatterThreshold")]
    pub shatter_threshold: u8,
}

impl BehaviorWorld for CracksState {
    fn init(config: Value) -> Result<CracksState, String> {
        let mut s = from_config(&config);
        if config.get("tiles").is_none()
            && visible_tiles(&s.tiles, &s.stress).iter().all(|tile| !*tile)
        {
            impact(&mut s, GRID_WIDTH / 2, GRID_HEIGHT / 2);
        }
        s.trigger_types = triggers(&s.tiles, &s.stress, &s.tiles, &s.stress, &[]);
        Ok(s)
    }

    fn restore(data: Value) -> Result<CracksState, String> {
        let mut s = from_config(&data);
        s.trigger_types = triggers(&s.tiles, &s.stress, &s.tiles, &s.stress, &[]);
        Ok(s)
    }

    fn on_input(
        mut state: CracksState,
        input: DeviceInput,
        _: &mut BehaviorContext,
    ) -> CracksState {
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
        record_breaks(&mut state, &ps, &forced);
        state.trigger_types = triggers(&pc, &ps, &state.tiles, &state.stress, &forced);
        state
    }

    fn on_tick(mut state: CracksState, _: &mut BehaviorContext) -> CracksState {
        let pc = state.tiles.clone();
        let ps = state.stress.clone();
        let mut forced = Vec::new();
        if state.pending_shatter {
            dissolve_pane(&mut state);
            state.pending_shatter = visible_tiles(&state.tiles, &state.stress)
                .iter()
                .any(|v| *v);
            if !state.pending_shatter {
                let struck = impact(&mut state, GRID_WIDTH / 2, GRID_HEIGHT / 2);
                record_breaks(&mut state, &[0; TILE_COUNT], &struck);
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
        record_breaks(&mut state, &ps, &forced);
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
            tile_intensities: Some(state.intensities),
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "stressPct" => state.stress_pct = number as u8,
            "branchPct" => state.branch_pct = number as u8,
            "propagationPct" => state.propagation_pct = number as u8,
            "shatterThreshold" => state.shatter_threshold = number as u8,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("stressPct", "Stress", 0, 100, 1),
            number_item("branchPct", "Branch", 0, 100, 1),
            number_item("propagationPct", "Propagation", 0, 100, 1),
            number_item("shatterThreshold", "Shatter Threshold", 1, 64, 1),
            action_item("impact", "Impact"),
            action_item("replacePane", "New Pane"),
        ]
    }

    fn reset_transport_phase(state: &mut Self) {
        state.tick_counter = 0;
    }
}

fn from_config(v: &Value) -> CracksState {
    CracksState {
        tiles: norm_tiles(array_items(v, "tiles").unwrap_or_default()),
        stress: norm_u8(array_items(v, "stress").unwrap_or_default()),
        pending_shatter: field(v, "pendingShatter")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        tick_counter: 0,
        trigger_types: Vec::new(),
        intensities: default_intensities(),
        stress_pct: capped_field(v, "stressPct", 20, 100),
        branch_pct: capped_field(v, "branchPct", 18, 100),
        propagation_pct: capped_field(v, "propagationPct", 100, 100),
        shatter_threshold: capped_field(v, "shatterThreshold", 24, 64).max(1),
    }
}

fn norm_tiles(v: &[Value]) -> Vec<u8> {
    let mut o = v
        .iter()
        .map(|v| v.as_u64().unwrap_or(0).min(3) as u8)
        .collect::<Vec<_>>();
    o.resize(TILE_COUNT, CLEAR);
    o
}
fn norm_u8(v: &[Value]) -> Vec<u8> {
    let mut o = v
        .iter()
        .map(|v| v.as_u64().unwrap_or(0).min(255) as u8)
        .collect::<Vec<_>>();
    o.resize(TILE_COUNT, 0);
    o
}

fn impact(s: &mut CracksState, x: usize, y: usize) -> Vec<usize> {
    let idx = grid_index(x, y);
    s.tiles[idx] = TIP;
    for dy in -1..=1 {
        for dx in -1..=1 {
            if let Some(index) = offset_tile(x, y, dx, dy) {
                s.stress[index] = s.stress[index].saturating_add(96);
            }
        }
    }
    vec![idx]
}
/// Sets the intensity of each `broken` tile by its stress, `before` the step or added in it.
fn record_breaks(s: &mut CracksState, before: &[u8], broken: &[usize]) {
    for &i in broken {
        let stress = f32::from(before[i].max(s.stress[i]));
        s.intensities[i] = strength_intensity(stress + BRITTLENESS, FULL_STRESS + BRITTLENESS);
    }
}
fn replace(s: &mut CracksState) {
    s.tiles.fill(CLEAR);
    s.stress.fill(0);
    s.intensities = default_intensities();
}
/// Clears a scattered share of the pane each tick, and all of it within four ticks.
fn dissolve_pane(s: &mut CracksState) {
    for i in 0..TILE_COUNT {
        if hash(s.tick_counter / 4, i) % 4 <= s.tick_counter % 4 {
            s.tiles[i] = CLEAR;
            s.stress[i] = 0;
            s.intensities[i] = DEFAULT_TILE_INTENSITY;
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
fn best_neighbor(s: &CracksState, i: usize, skip: &[usize]) -> Option<usize> {
    let mut best = None;
    let mut best_stress = 0;
    for neighbor in surrounding_tiles(i % GRID_WIDTH, i / GRID_WIDTH)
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
            for neighbor in surrounding_tiles(x, y) {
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
