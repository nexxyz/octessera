use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behavior_random::{tile_hash, tile_roll_pct};
use crate::behaviors::native_impl::config_items::{action_item, number_item};
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::restore_trigger_types;
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const VISIBLE: u8 = 48;
const RAINDROP: u8 = 16;
/// Below this Rain, rain falls as cloudbursts of `CLOUDBURST / Rain` raindrops' water (rounded up)
/// that much less often, the same water in all, so a light rain still runs as a visible trickle
/// instead of drying before it gathers, and the bursts shrink to single raindrops by Rain 8.
const SHOWER_BELOW: u8 = 10;
const CLOUDBURST: u8 = 8;
const ACTIVATE: u8 = 72;
/// A fresh world starts damp, just under visible, so its first streams gather right away.
const DAMP: u8 = 40;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RiversState {
    pub height: Vec<u8>,
    pub water: Vec<u8>,
    pub sediment: Vec<u8>,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "rainPct")]
    pub rain_pct: u8,
    #[serde(rename = "flowPct")]
    pub flow_pct: u8,
    #[serde(rename = "erosionPct")]
    pub erosion_pct: u8,
    #[serde(rename = "evaporationPct")]
    pub evaporation_pct: u8,
    #[serde(rename = "tickCounter", skip_serializing, skip_deserializing)]
    pub tick_counter: u64,
    #[serde(skip)]
    pub erosion_count: usize,
}
#[derive(Default, Deserialize)]
struct Config {
    height: Option<Vec<Value>>,
    water: Option<Vec<Value>>,
    sediment: Option<Vec<Value>>,
    #[serde(rename = "triggerTypes")]
    trigger_types: Option<Vec<TileTriggerType>>,
    #[serde(rename = "rainPct")]
    rain_pct: Option<Value>,
    #[serde(rename = "flowPct")]
    flow_pct: Option<Value>,
    #[serde(rename = "erosionPct")]
    erosion_pct: Option<Value>,
    #[serde(rename = "evaporationPct")]
    evaporation_pct: Option<Value>,
}

impl BehaviorWorld for RiversState {
    fn init(config: Value) -> Result<RiversState, String> {
        let mut s = from_config(config);
        s.trigger_types = triggers(&s.water, &s.water, &[]);
        Ok(s)
    }

    fn restore(data: Value) -> Result<RiversState, String> {
        let mut s = from_config(data);
        s.trigger_types = triggers(&s.water, &s.water, &[]);
        Ok(s)
    }

    fn save(state: &RiversState) -> Result<Value, String> {
        let mut s = state.clone();
        normalize(&mut s);
        serde_json::to_value(s).map_err(|e| e.to_string())
    }

    fn on_input(
        mut state: RiversState,
        input: DeviceInput,
        _: &mut BehaviorContext,
    ) -> RiversState {
        normalize(&mut state);
        let prev = state.water.clone();
        let mut forced = Vec::new();
        match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let i = grid_index(x, y);
                let old = state.water[i];
                state.water[i] = state.water[i].saturating_add(96);
                state.height[i] = state.height[i].saturating_sub(16);
                if state.water[i] > old {
                    forced.push(i)
                }
                state.erosion_count = 1
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "rainBurst" =>
            {
                for (x, y) in [(1, 6), (3, 7), (5, 6), (6, 7)] {
                    let i = grid_index(x, y);
                    let old = state.water[i];
                    state.water[i] = state.water[i].saturating_add(64);
                    if state.water[i] > old && state.water[i] >= VISIBLE {
                        forced.push(i)
                    }
                }
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "resetTerrain" =>
            {
                state.height = default_height();
                state.water.fill(0);
                state.sediment.fill(0);
                state.erosion_count = 0
            }
            _ => return state,
        }
        state.trigger_types = triggers(&prev, &state.water, &forced);
        state
    }

    fn on_tick(mut state: RiversState, _: &mut BehaviorContext) -> RiversState {
        normalize(&mut state);
        let ph = state.height.clone();
        let pw = state.water.clone();
        let ps = state.sediment.clone();
        let mut nh = ph.clone();
        let mut nw = pw.clone();
        let mut ns = ps.clone();
        let mut changed = [false; TILE_COUNT];
        let mut forced = Vec::new();
        for (i, water) in nw.iter_mut().enumerate().take(TILE_COUNT) {
            if let Some(drop) = raindrop(state.rain_pct, state.tick_counter, i) {
                let old = *water;
                *water = water.saturating_add(drop);
                if *water > old && *water >= VISIBLE {
                    forced.push(i)
                }
            }
        }
        let rain_water = nw.clone();
        nw.fill(0);
        for i in 0..TILE_COUNT {
            let w = rain_water[i];
            if w == 0 {
                continue;
            }
            if state.flow_pct > 0 {
                let amt = (u16::from(w) * u16::from(state.flow_pct) / 100)
                    .max(1)
                    .min(u16::from(w)) as u8;
                if let Some(dest) = lowest(&ph, &rain_water, i) {
                    nw[i] = nw[i].saturating_add(w - amt);
                    nw[dest] = nw[dest].saturating_add(amt);
                    if tile_roll_pct(state.tick_counter, i, 13) < u32::from(state.erosion_pct) {
                        nh[i] = nh[i].saturating_sub(1);
                        ns[dest] = ns[dest].saturating_add(1);
                        changed[i] = true
                    }
                    continue;
                }
                if i < GRID_WIDTH {
                    nw[i] = nw[i].saturating_add(w - amt);
                    continue;
                }
            }
            nw[i] = nw[i].saturating_add(w)
        }
        for i in 0..TILE_COUNT {
            if state.evaporation_pct > 0 && nw[i] > 0 {
                let evap = (u32::from(nw[i]) * u32::from(state.evaporation_pct) * 16 / 10_000)
                    .max(1) as u8;
                nw[i] = nw[i].saturating_sub(evap)
            }
            if ns[i] > 0 && tile_roll_pct(state.tick_counter, i, 29) < u32::from(state.erosion_pct)
            {
                nh[i] = nh[i].saturating_add(1);
                ns[i] = ns[i].saturating_sub(1);
                changed[i] = true
            }
        }
        state.height = nh;
        state.water = nw;
        state.sediment = ns;
        state.erosion_count = changed.iter().filter(|v| **v).count();
        state.tick_counter = state.tick_counter.wrapping_add(1);
        state.trigger_types = triggers(&pw, &state.water, &forced);
        state
    }

    fn render_model(s: &RiversState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: s.water.iter().map(|v| *v >= VISIBLE).collect(),
            palette: crate::BehaviorRenderPalette {
                active: [80, 180, 255],
                inactive: crate::palette::BLACK,
                stable: [40, 90, 180],
            },
            trigger_types: Some(s.trigger_types.clone()),
            tile_colors: None,
        }
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("rainPct", "Rain", 0, 100, 1),
            number_item("flowPct", "Flow", 0, 100, 1),
            number_item("erosionPct", "Erosion", 0, 100, 1),
            number_item("evaporationPct", "Evaporation", 0, 100, 1),
            action_item("rainBurst", "Rain Burst"),
            action_item("resetTerrain", "Reset Terrain"),
        ]
    }

    fn reset_transport_phase(state: &mut Self) {
        state.tick_counter = 0;
    }
}
fn from_config(v: Value) -> RiversState {
    let c: Config = serde_json::from_value(v).unwrap_or_default();
    let mut s = RiversState {
        height: norm_with_defaults(c.height, default_height()),
        water: norm(c.water, vec![DAMP; TILE_COUNT]),
        sediment: norm(c.sediment, vec![0; TILE_COUNT]),
        trigger_types: restore_trigger_types(c.trigger_types),
        rain_pct: num(c.rain_pct, 20),
        flow_pct: num(c.flow_pct, 50),
        erosion_pct: num(c.erosion_pct, 15),
        evaporation_pct: num(c.evaporation_pct, 50),
        tick_counter: 0,
        erosion_count: 0,
    };
    normalize(&mut s);
    s
}
fn normalize(s: &mut RiversState) {
    s.height = norm_with_defaults(
        Some(s.height.iter().map(|v| Value::from(*v)).collect()),
        default_height(),
    );
    s.water = norm(
        Some(s.water.iter().map(|v| Value::from(*v)).collect()),
        vec![0; TILE_COUNT],
    );
    s.sediment = norm(
        Some(s.sediment.iter().map(|v| Value::from(*v)).collect()),
        vec![0; TILE_COUNT],
    );
    s.trigger_types = restore_trigger_types(Some(s.trigger_types.clone()));
    s.rain_pct = s.rain_pct.min(100);
    s.flow_pct = s.flow_pct.min(100);
    s.erosion_pct = s.erosion_pct.min(100);
    s.evaporation_pct = s.evaporation_pct.min(100)
}
/// Hills along the top row, falling toward the bottom row, so the water runs down the panel and
/// spills off its bottom edge.
fn default_height() -> Vec<u8> {
    (0..TILE_COUNT)
        .map(|i| {
            let x = i % GRID_WIDTH;
            let y = i / GRID_WIDTH;
            (68 + y as i32 * 16 + ((x * 17 + y * 11) % 24) as i32).clamp(0, 255) as u8
        })
        .collect()
}
fn norm(v: Option<Vec<Value>>, d: Vec<u8>) -> Vec<u8> {
    let mut o = v
        .unwrap_or_default()
        .into_iter()
        .map(|v| v.as_u64().unwrap_or(0).min(255) as u8)
        .collect::<Vec<_>>();
    if o.is_empty() {
        return d;
    }
    o.resize(TILE_COUNT, 0);
    o
}
fn norm_with_defaults(v: Option<Vec<Value>>, defaults: Vec<u8>) -> Vec<u8> {
    let Some(values) = v else {
        return defaults;
    };
    let mut out = defaults;
    for (i, value) in values.into_iter().take(TILE_COUNT).enumerate() {
        out[i] = value.as_u64().unwrap_or(u64::from(out[i])).min(255) as u8;
    }
    out
}
fn num(v: Option<Value>, d: u8) -> u8 {
    v.and_then(|v| v.as_u64())
        .map(|v| v.min(100) as u8)
        .unwrap_or(d)
}
fn neigh(i: usize) -> impl Iterator<Item = usize> {
    let x = i % GRID_WIDTH;
    let y = i / GRID_WIDTH;
    [(0, 1), (1, 0), (0, -1), (-1, 0)]
        .into_iter()
        .filter_map(move |(dx, dy)| Some((x.checked_add_signed(dx)?, y.checked_add_signed(dy)?)))
        .filter(|(x, y)| *x < GRID_WIDTH && *y < GRID_HEIGHT)
        .map(|(x, y)| grid_index(x, y))
}
fn lowest(h: &[u8], w: &[u8], i: usize) -> Option<usize> {
    let here = u16::from(h[i]) + u16::from(w[i]);
    neigh(i)
        .filter(|n| u16::from(h[*n]) + u16::from(w[*n]) < here)
        .min_by_key(|n| u16::from(h[*n]) + u16::from(w[*n]))
}
/// The water rain adds to tile `i` on `tick`, if any.
fn raindrop(rain_pct: u8, tick: u64, i: usize) -> Option<u8> {
    if rain_pct >= SHOWER_BELOW {
        return (tile_roll_pct(tick, i, 7) < u32::from(rain_pct)).then_some(RAINDROP);
    }
    let burst = CLOUDBURST.div_ceil(rain_pct.max(1));
    let odds = 100 * u64::from(burst);
    (tile_hash(tick, i) % odds < u64::from(rain_pct)).then_some(burst * RAINDROP)
}
fn triggers(p: &[u8], n: &[u8], forced: &[usize]) -> Vec<TileTriggerType> {
    let mut t = (0..TILE_COUNT)
        .map(|i| {
            if p[i] < ACTIVATE && n[i] >= ACTIVATE {
                TileTriggerType::Activate
            } else if p[i] >= VISIBLE && n[i] < VISIBLE {
                TileTriggerType::Deactivate
            } else if n[i] >= VISIBLE {
                TileTriggerType::Stable
            } else {
                TileTriggerType::None
            }
        })
        .collect::<Vec<_>>();
    for i in forced {
        t[*i] = TileTriggerType::Activate
    }
    t
}

#[cfg(test)]
mod tests;
