use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behavior_random::tile_hash as hash;
use crate::behaviors::native_impl::config_items::{action_item, number_item};
use crate::behaviors::native_impl::grid_transitions::activate_tiles;
use crate::behaviors::native_impl::grid_transitions::{PlayedTiles, TILE_COUNT};
use crate::behaviors::native_impl::state_codec::{array_items, capped_field, field};
use crate::behaviors::particle_world::{
    count_to_grow, occupied_tiles, particle_axis, unplaced, world_tile, UNIT, WORLD_MAX_X,
    WORLD_MAX_Y,
};
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const MAX_AGENTS: usize = 32;
const VISIBLE: u8 = 12;
const ACTIVATE: u8 = 80;
const DX: [i16; 8] = [1, 1, 0, -1, -1, -1, 0, 1];
const DY: [i16; 8] = [0, 1, 1, 1, 0, -1, -1, -1];

/// Food placed by a press; layout food is 1. The drifting layout never moves pressed food.
const PRESSED_FOOD: u8 = 2;
/// One step in this many, each way, an agent wanders off its course, so no swarm settles into a loop.
const WANDER_ODDS: u64 = 16;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhysarumState {
    pub x: Vec<i16>,
    pub y: Vec<i16>,
    pub heading: Vec<u8>,
    #[serde(rename = "activeCount")]
    pub active_count: usize,
    pub trail: Vec<u8>,
    pub food: Vec<u8>,
    #[serde(rename = "foodPattern")]
    pub food_pattern: u8,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(skip)]
    pub played: PlayedTiles,
    #[serde(rename = "agentCount")]
    pub agent_count: usize,
    #[serde(rename = "senseDistance")]
    pub sense_distance: u8,
    #[serde(rename = "turnBiasPct")]
    pub turn_bias_pct: u8,
    #[serde(rename = "depositAmount")]
    pub deposit_amount: u8,
    #[serde(rename = "evaporationPct")]
    pub evaporation_pct: u8,
    #[serde(rename = "tickCounter", skip_serializing, skip_deserializing)]
    pub tick_counter: u64,
    /// The count set while it ran, or a saved count still to grow to, which its next step brings
    /// it to (Agent Count already says it, so a settings read sees the count asked for).
    #[serde(skip)]
    pub count_target: Option<usize>,
}

impl BehaviorWorld for PhysarumState {
    fn action_setting_keys() -> &'static [&'static str] {
        &["foodPattern"]
    }

    fn init(config: Value) -> Result<PhysarumState, String> {
        let mut s = from_config(&config);
        seed_if_empty(&mut s);
        s.trigger_types = triggers(&render(&s), &s.trail, &render(&s), &s.trail, &[]);
        Ok(s)
    }

    fn restore(data: Value) -> Result<PhysarumState, String> {
        let mut s = from_config(&data);
        s.trigger_types = triggers(&render(&s), &s.trail, &render(&s), &s.trail, &[]);
        Ok(s)
    }

    fn on_input(
        mut state: PhysarumState,
        input: DeviceInput,
        _: &mut BehaviorContext,
    ) -> PhysarumState {
        let pv = render(&state);
        let pt = state.trail.clone();
        let forced = match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let i = grid_index(x, y);
                state.food[i] = if state.food[i] > 0 { 0 } else { PRESSED_FOOD };
                vec![]
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "relocateFood" =>
            {
                state.food_pattern = (state.food_pattern + 1) % 4;
                apply_food(&mut state);
                vec![]
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "seedSlime" =>
            {
                state.trail.fill(0);
                seed_agents(&mut state);
                agent_tiles(&state)
            }
            _ => return state,
        };
        state.trigger_types = triggers(&pv, &pt, &render(&state), &state.trail, &forced);
        state.played.note_input(&pv);
        state
    }

    fn on_tick(mut state: PhysarumState, _: &mut BehaviorContext) -> PhysarumState {
        let pv = render(&state);
        let pt = state.trail.clone();
        let previous_agents = agent_occupancy(&state);
        if let Some(count) = state.count_target.take() {
            set_agent_count(&mut state, count);
        }
        let trail_snapshot = state.trail.clone();
        let food_snapshot = state.food.clone();
        let ox = state.x.clone();
        let oy = state.y.clone();
        let oh = state.heading.clone();
        for i in 0..state.active_count {
            let h = oh[i];
            let ahead = sample(&state, &trail_snapshot, &food_snapshot, ox[i], oy[i], h);
            let left = sample(
                &state,
                &trail_snapshot,
                &food_snapshot,
                ox[i],
                oy[i],
                (h + 1) % 8,
            );
            let right = sample(
                &state,
                &trail_snapshot,
                &food_snapshot,
                ox[i],
                oy[i],
                (h + 7) % 8,
            );
            let wander = hash(state.tick_counter, i + 64) % WANDER_ODDS;
            state.heading[i] = if wander < 2 {
                (h + 1 + 6 * wander as u8) % 8
            } else if should_turn(&state, i, left, ahead) && left >= right {
                (h + 1) % 8
            } else if should_turn(&state, i, right, ahead) && right > left {
                (h + 7) % 8
            } else {
                h
            };
            state.x[i] += DX[state.heading[i] as usize] * UNIT;
            state.y[i] += DY[state.heading[i] as usize] * UNIT;
            reflect(&mut state, i);
            let c = world_tile(state.x[i], state.y[i]);
            state.trail[c] = state.trail[c].saturating_add(state.deposit_amount);
        }
        for v in &mut state.trail {
            *v = (*v as u16 * (100 - u16::from(state.evaporation_pct)) / 100) as u8;
        }
        state.tick_counter = state.tick_counter.wrapping_add(1);
        drift_food(&mut state);
        let entered = agent_entries(&previous_agents, &agent_occupancy(&state));
        let nv = render(&state);
        state.trigger_types = triggers(&pv, &pt, &nv, &state.trail, &entered);
        state.played.pair(&mut state.trigger_types, &pv, &nv);
        state
    }

    fn settle_inputs(state: &mut PhysarumState, lit: &[bool], played: bool) {
        state.played.settle_inputs(lit, played);
    }

    fn render_model(state: &PhysarumState) -> BehaviorRenderModel {
        let tiles = render(state);
        BehaviorRenderModel {
            tiles,
            palette: crate::BehaviorRenderPalette {
                active: [240, 255, 140],
                inactive: crate::palette::BLACK,
                stable: [160, 180, 70],
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: None,
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "senseDistance" => state.sense_distance = number as u8,
            "turnBiasPct" => state.turn_bias_pct = number as u8,
            "depositAmount" => state.deposit_amount = number as u8,
            "evaporationPct" => state.evaporation_pct = number as u8,
            "agentCount" => {
                state.agent_count = (number as usize).clamp(1, MAX_AGENTS);
                state.count_target = Some(state.agent_count);
            }
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("agentCount", "Agent Count", 1, 32, 1),
            number_item("senseDistance", "Sense Distance", 1, 3, 1),
            number_item("turnBiasPct", "Turn Bias", 0, 100, 1),
            number_item("depositAmount", "Deposit Amount", 1, 64, 1),
            number_item("evaporationPct", "Evaporation", 0, 100, 1),
            action_item("relocateFood", "Relocate Food"),
            action_item("seedSlime", "Regather Slime"),
        ]
    }

    fn reset_transport_phase(state: &mut Self) {
        state.tick_counter = 0;
    }
}

fn from_config(v: &Value) -> PhysarumState {
    let ac = field(v, "agentCount")
        .or(field(v, "activeCount"))
        .and_then(Value::as_u64)
        .map_or(20, |count| count.min(32) as usize)
        .clamp(1, MAX_AGENTS);
    let (active_count, count_target) = count_to_grow(v, ac);
    let mut s = PhysarumState {
        x: particle_axis(array_items(v, "x"), 0, 0, WORLD_MAX_X, MAX_AGENTS),
        y: particle_axis(array_items(v, "y"), 0, 0, WORLD_MAX_Y, MAX_AGENTS),
        heading: norm_h(array_items(v, "heading")),
        active_count,
        trail: norm_u8(array_items(v, "trail")),
        food: norm_food(array_items(v, "food")),
        food_pattern: capped_field(v, "foodPattern", 0, 3),
        trigger_types: Vec::new(),
        played: PlayedTiles::default(),
        agent_count: ac,
        sense_distance: capped_field(v, "senseDistance", 1, 3).max(1),
        turn_bias_pct: capped_field(v, "turnBiasPct", 55, 100),
        deposit_amount: capped_field(v, "depositAmount", 18, 64).max(1),
        evaporation_pct: capped_field(v, "evaporationPct", 18, 100),
        tick_counter: 0,
        count_target,
    };
    for i in s.active_count..MAX_AGENTS {
        s.x[i] = 0;
        s.y[i] = 0;
        s.heading[i] = 0
    }
    s
}
fn norm_h(v: Option<&[Value]>) -> Vec<u8> {
    let mut o = v
        .unwrap_or_default()
        .iter()
        .map(|v| (v.as_u64().unwrap_or(0) % 8) as u8)
        .collect::<Vec<_>>();
    o.resize(MAX_AGENTS, 0);
    o.truncate(MAX_AGENTS);
    o
}
fn norm_u8(v: Option<&[Value]>) -> Vec<u8> {
    let mut o = v
        .unwrap_or_default()
        .iter()
        .map(|v| v.as_u64().unwrap_or(0).min(255) as u8)
        .collect::<Vec<_>>();
    o.resize(TILE_COUNT, 0);
    o
}
fn norm_food(v: Option<&[Value]>) -> Vec<u8> {
    let mut o = v
        .unwrap_or_default()
        .iter()
        .map(|v| v.as_u64().unwrap_or(0).min(u64::from(PRESSED_FOOD)) as u8)
        .collect::<Vec<_>>();
    o.resize(TILE_COUNT, 0);
    o
}

fn render(s: &PhysarumState) -> Vec<bool> {
    let mut r = (0..TILE_COUNT)
        .map(|i| s.trail[i] >= VISIBLE || s.food[i] > 0)
        .collect::<Vec<_>>();
    for i in 0..s.active_count {
        r[world_tile(s.x[i], s.y[i])] = true;
    }
    r
}
fn agent_tiles(s: &PhysarumState) -> Vec<usize> {
    (0..s.active_count)
        .map(|i| world_tile(s.x[i], s.y[i]))
        .collect()
}
fn agent_occupancy(s: &PhysarumState) -> Vec<bool> {
    occupied_tiles(&s.x, &s.y, s.active_count)
}
fn agent_entries(previous: &[bool], next: &[bool]) -> Vec<usize> {
    (0..TILE_COUNT)
        .filter(|index| !previous[*index] && next[*index])
        .collect()
}
fn triggers(
    pv: &[bool],
    pt: &[u8],
    nv: &[bool],
    nt: &[u8],
    forced: &[usize],
) -> Vec<TileTriggerType> {
    let mut t = (0..TILE_COUNT)
        .map(|i| {
            if !pv[i] && nv[i] && nt[i] >= ACTIVATE {
                TileTriggerType::Activate
            } else if pv[i] && !nv[i] {
                TileTriggerType::Deactivate
            } else if nv[i] {
                TileTriggerType::Stable
            } else {
                TileTriggerType::None
            }
        })
        .collect::<Vec<_>>();
    activate_tiles(&mut t, forced);
    for i in 0..TILE_COUNT {
        if pt[i] < ACTIVATE && nt[i] >= ACTIVATE {
            t[i] = TileTriggerType::Activate;
        }
    }
    t
}
fn sample(s: &PhysarumState, trail: &[u8], food: &[u8], x: i16, y: i16, h: u8) -> u16 {
    let d = i16::from(s.sense_distance) * UNIT;
    let nx = (x + DX[h as usize] * d).clamp(0, WORLD_MAX_X);
    let ny = (y + DY[h as usize] * d).clamp(0, WORLD_MAX_Y);
    let c = world_tile(nx, ny);
    u16::from(trail[c]) + u16::from(food[c] > 0) * 255
}
fn should_turn(s: &PhysarumState, index: usize, side: u16, ahead: u16) -> bool {
    if side <= ahead {
        return false;
    }
    if side - ahead >= 16 {
        return true;
    }
    hash(s.tick_counter, index) % 100 < u64::from(s.turn_bias_pct)
}
fn reflect(s: &mut PhysarumState, i: usize) {
    if s.x[i] < 0 {
        s.x[i] = 0;
        s.heading[i] = (4 + 8 - s.heading[i]) % 8
    }
    if s.y[i] < 0 {
        s.y[i] = 0;
        s.heading[i] = (8 - s.heading[i]) % 8
    }
    if s.x[i] > WORLD_MAX_X {
        s.x[i] = WORLD_MAX_X;
        s.heading[i] = (4 + 8 - s.heading[i]) % 8
    }
    if s.y[i] > WORLD_MAX_Y {
        s.y[i] = WORLD_MAX_Y;
        s.heading[i] = (8 - s.heading[i]) % 8
    }
}
fn seed_if_empty(s: &mut PhysarumState) {
    if unplaced(&s.x, &s.y, s.active_count) {
        seed_agents(s);
        apply_food(s)
    }
}
/// Brings a running swarm to the Agent Count set while it ran: the newest agents leave, or new
/// ones set out from a member's tile on a random heading.
fn set_agent_count(s: &mut PhysarumState, count: usize) {
    let count = count.clamp(1, MAX_AGENTS);
    let mut rng = crate::behavior_random::rng();
    for i in s.active_count..count {
        let from = i % s.active_count;
        (s.x[i], s.y[i]) = (s.x[from], s.y[from]);
        s.heading[i] = rand::Rng::gen_range(&mut rng, 0..8);
    }
    s.active_count = count;
    s.agent_count = count;
}
fn seed_agents(s: &mut PhysarumState) {
    for i in 0..s.active_count {
        let col = (i % 5) as i16;
        let row = (i / 5) as i16;
        s.x[i] = 48 + col * 4;
        s.y[i] = 48 + row * 4;
        s.heading[i] = (i % 8) as u8
    }
}
fn apply_food(s: &mut PhysarumState) {
    s.food.fill(0);
    match s.food_pattern {
        0 => {
            for (x, y) in drifting_food(s.tick_counter) {
                s.food[grid_index(x, y)] = 1
            }
        }
        1 => {
            for (x, y) in [(3, 3), (4, 3), (3, 4), (4, 4)] {
                s.food[grid_index(x, y)] = 1
            }
        }
        2 => {
            for y in 0..GRID_HEIGHT {
                s.food[grid_index(0, y)] = 1;
                s.food[grid_index(7, y)] = 1
            }
        }
        _ => {
            for x in 0..GRID_WIDTH {
                s.food[grid_index(x, 0)] = 1;
                s.food[grid_index(x, 7)] = 1
            }
        }
    }
}
/// Moves the drifting food one step along the edges; food placed by a press stays put.
fn drift_food(s: &mut PhysarumState) {
    if s.food_pattern != 0 {
        return;
    }
    for (x, y) in drifting_food(s.tick_counter.wrapping_sub(1)) {
        if s.food[grid_index(x, y)] == 1 {
            s.food[grid_index(x, y)] = 0;
        }
    }
    for (x, y) in drifting_food(s.tick_counter) {
        let food = &mut s.food[grid_index(x, y)];
        *food = (*food).max(1);
    }
}

fn drifting_food(tick: u64) -> [(usize, usize); 4] {
    let offset = (tick as usize) % GRID_WIDTH;
    [(offset, 0), (7 - offset, 7), (0, offset), (7, 7 - offset)]
}

#[cfg(test)]
mod tests;
