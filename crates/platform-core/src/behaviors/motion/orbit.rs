use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behavior_random::dithered_pct;
use crate::behaviors::native_impl::config_items::{action_item, enum_item, number_item};
use crate::behaviors::native_impl::grid_transitions::trigger_types_from_tiles;
use crate::behaviors::native_impl::state_codec::restore_trigger_types;
use crate::behaviors::particle_world::{
    bounce_axis, occupied_tiles, particle_axis, unplaced, world_tile, UNIT, WORLD_MAX_X,
    WORLD_MAX_Y,
};
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const MAX_PARTICLES: usize = 16;
const SPEED: i16 = 14;
const REPEL: &[&str] = &["off", "always"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrbitState {
    pub x: Vec<i16>,
    pub y: Vec<i16>,
    pub vx: Vec<i16>,
    pub vy: Vec<i16>,
    #[serde(rename = "attractorX")]
    pub attractor_x: i16,
    #[serde(rename = "attractorY")]
    pub attractor_y: i16,
    #[serde(rename = "attractorVx")]
    pub attractor_vx: i16,
    #[serde(rename = "attractorVy")]
    pub attractor_vy: i16,
    #[serde(rename = "activeCount")]
    pub active_count: usize,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "attractionPct")]
    pub attraction_pct: u8,
    #[serde(rename = "orbitPct")]
    pub orbit_pct: u8,
    #[serde(rename = "repelMode")]
    pub repel_mode: String,
    #[serde(rename = "tickCounter", skip_serializing, skip_deserializing)]
    pub tick_counter: u64,
}

#[derive(Default, Deserialize)]
struct Config {
    x: Option<Vec<Value>>,
    y: Option<Vec<Value>>,
    vx: Option<Vec<Value>>,
    vy: Option<Vec<Value>>,
    #[serde(rename = "attractorX")]
    attractor_x: Option<Value>,
    #[serde(rename = "attractorY")]
    attractor_y: Option<Value>,
    #[serde(rename = "attractorVx")]
    attractor_vx: Option<Value>,
    #[serde(rename = "attractorVy")]
    attractor_vy: Option<Value>,
    #[serde(rename = "activeCount")]
    active_count: Option<Value>,
    #[serde(rename = "particleCount")]
    particle_count: Option<Value>,
    #[serde(rename = "triggerTypes")]
    trigger_types: Option<Vec<TileTriggerType>>,
    #[serde(rename = "attractionPct")]
    attraction_pct: Option<Value>,
    #[serde(rename = "orbitPct")]
    orbit_pct: Option<Value>,
    #[serde(rename = "repelMode")]
    repel_mode: Option<String>,
}

impl BehaviorWorld for OrbitState {
    fn init(config: Value) -> Result<OrbitState, String> {
        let mut s = from_config(config);
        seed_if_empty(&mut s);
        s.trigger_types = triggers(&occupancy(&s), &occupancy(&s), None);
        Ok(s)
    }

    fn restore(data: Value) -> Result<OrbitState, String> {
        let mut s = from_config(data);
        s.trigger_types = triggers(&occupancy(&s), &occupancy(&s), None);
        Ok(s)
    }

    fn save(state: &OrbitState) -> Result<Value, String> {
        let mut s = state.clone();
        normalize(&mut s);
        serde_json::to_value(s).map_err(|e| e.to_string())
    }

    fn on_input(mut state: OrbitState, input: DeviceInput, _: &mut BehaviorContext) -> OrbitState {
        normalize(&mut state);
        let prev = occupancy(&state);
        let mut force = None;
        match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                state.attractor_x = x as i16 * UNIT;
                state.attractor_y = y as i16 * UNIT;
                force = Some(grid_index(x, y));
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "resetOrbit" =>
            {
                reset_orbit(&mut state);
                force = Some(attractor_tile(&state));
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "nudgeAttractor" =>
            {
                nudge(&mut state)
            }
            _ => return state,
        }
        state.trigger_types = triggers(&prev, &occupancy(&state), force);
        state
    }

    fn on_tick(mut state: OrbitState, _: &mut BehaviorContext) -> OrbitState {
        normalize(&mut state);
        let prev = occupancy(&state);
        let ox = state.x.clone();
        let oy = state.y.clone();
        for i in 0..state.active_count {
            let dx = state.attractor_x - ox[i];
            let dy = state.attractor_y - oy[i];
            let pull = dithered_pct(state.attraction_pct, 5, state.tick_counter, i, 71);
            let swirl = dithered_pct(state.orbit_pct, 5, state.tick_counter, i, 73);
            let pullx = dx.signum() * pull;
            let pully = dy.signum() * pull;
            let tangx = -dy.signum() * swirl;
            let tangy = dx.signum() * swirl;
            let repel = if state.repel_mode == "always" { -1 } else { 1 };
            state.vx[i] = (state.vx[i] + pullx * repel + tangx).clamp(-SPEED, SPEED);
            state.vy[i] = (state.vy[i] + pully * repel + tangy).clamp(-SPEED, SPEED);
            if state.vx[i] == 0 && state.vy[i] == 0 {
                state.vx[i] = 1;
                state.vy[i] = 1;
            }
            state.x[i] += state.vx[i];
            state.y[i] += state.vy[i];
            reflect_particle(&mut state, i);
        }
        state.attractor_x += state.attractor_vx;
        state.attractor_y += state.attractor_vy;
        reflect_attractor(&mut state);
        state.tick_counter = state.tick_counter.wrapping_add(1);
        state.trigger_types = triggers(&prev, &occupancy(&state), None);
        state
    }

    fn render_model(state: &OrbitState) -> BehaviorRenderModel {
        let mut tiles = occupancy(state);
        tiles[attractor_tile(state)] = true;
        BehaviorRenderModel {
            tiles,
            palette: crate::BehaviorRenderPalette {
                active: [255, 210, 120],
                inactive: crate::palette::BLACK,
                stable: [140, 120, 255],
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
        }
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("particleCount", "Particle Count", 1, 16, 1),
            number_item("attractionPct", "Attraction", 0, 100, 1),
            number_item("orbitPct", "Orbit", 0, 100, 1),
            enum_item("repelMode", "Repel Mode", REPEL),
            action_item("resetOrbit", "Reset Orbit"),
            action_item("nudgeAttractor", "Nudge Attractor"),
        ]
    }

    fn reset_transport_phase(state: &mut Self) {
        state.tick_counter = 0;
    }
}

fn from_config(v: Value) -> OrbitState {
    let c: Config = serde_json::from_value(v).unwrap_or_default();
    let mut s = OrbitState {
        x: particle_axis(c.x, 0, 0, WORLD_MAX_X, MAX_PARTICLES),
        y: particle_axis(c.y, 0, 0, WORLD_MAX_Y, MAX_PARTICLES),
        vx: particle_axis(c.vx, 1, -SPEED, SPEED, MAX_PARTICLES),
        vy: particle_axis(c.vy, 1, -SPEED, SPEED, MAX_PARTICLES),
        attractor_x: val(c.attractor_x, GRID_WIDTH as i16 * 8, 0, WORLD_MAX_X),
        attractor_y: val(c.attractor_y, GRID_HEIGHT as i16 * 8, 0, WORLD_MAX_Y),
        attractor_vx: val(c.attractor_vx, 3, -SPEED, SPEED),
        attractor_vy: val(c.attractor_vy, 2, -SPEED, SPEED),
        active_count: num(c.particle_count.or(c.active_count), 8, 16) as usize,
        trigger_types: restore_trigger_types(c.trigger_types),
        attraction_pct: num(c.attraction_pct, 45, 100),
        orbit_pct: num(c.orbit_pct, 55, 100),
        repel_mode: repel(c.repel_mode),
        tick_counter: 0,
    };
    normalize(&mut s);
    s
}
fn normalize(s: &mut OrbitState) {
    s.x = particle_axis(
        Some(s.x.iter().map(|v| Value::from(*v)).collect()),
        0,
        0,
        WORLD_MAX_X,
        MAX_PARTICLES,
    );
    s.y = particle_axis(
        Some(s.y.iter().map(|v| Value::from(*v)).collect()),
        0,
        0,
        WORLD_MAX_Y,
        MAX_PARTICLES,
    );
    s.vx = particle_axis(
        Some(s.vx.iter().map(|v| Value::from(*v)).collect()),
        1,
        -SPEED,
        SPEED,
        MAX_PARTICLES,
    );
    s.vy = particle_axis(
        Some(s.vy.iter().map(|v| Value::from(*v)).collect()),
        1,
        -SPEED,
        SPEED,
        MAX_PARTICLES,
    );
    s.active_count = s.active_count.clamp(1, MAX_PARTICLES);
    s.attraction_pct = s.attraction_pct.min(100);
    s.orbit_pct = s.orbit_pct.min(100);
    s.repel_mode = repel(Some(s.repel_mode.clone()));
    s.trigger_types = restore_trigger_types(Some(s.trigger_types.clone()));
    for i in s.active_count..MAX_PARTICLES {
        s.x[i] = 0;
        s.y[i] = 0;
        s.vx[i] = 1;
        s.vy[i] = 1
    }
}
fn val(v: Option<Value>, d: i16, min: i16, max: i16) -> i16 {
    v.and_then(|v| v.as_i64())
        .unwrap_or(i64::from(d))
        .clamp(i64::from(min), i64::from(max)) as i16
}
fn num(v: Option<Value>, d: u8, max: u8) -> u8 {
    v.and_then(|v| v.as_u64())
        .map(|v| v.clamp(1, u64::from(max)) as u8)
        .unwrap_or(d)
}
fn repel(v: Option<String>) -> String {
    let v = v.unwrap_or_else(|| "off".into());
    if REPEL.contains(&v.as_str()) {
        v
    } else {
        "off".into()
    }
}
fn attractor_tile(s: &OrbitState) -> usize {
    world_tile(s.attractor_x, s.attractor_y)
}
fn occupancy(s: &OrbitState) -> Vec<bool> {
    occupied_tiles(&s.x, &s.y, s.active_count)
}
fn triggers(p: &[bool], n: &[bool], force: Option<usize>) -> Vec<TileTriggerType> {
    let mut t = trigger_types_from_tiles(p, n);
    if let Some(i) = force {
        t[i] = TileTriggerType::Activate;
    }
    t
}
fn seed_if_empty(s: &mut OrbitState) {
    if unplaced(&s.x, &s.y, s.active_count) {
        reset_orbit(s)
    }
}
fn reset_orbit(s: &mut OrbitState) {
    s.attractor_x = 64;
    s.attractor_y = 64;
    s.attractor_vx = 3;
    s.attractor_vy = 2;
    for i in 0..s.active_count {
        let (dx, dy) = [
            (24, 0),
            (16, 16),
            (0, 24),
            (-16, 16),
            (-24, 0),
            (-16, -16),
            (0, -24),
            (16, -16),
            (37, 15),
            (15, 37),
            (-15, 37),
            (-37, 15),
            (-37, -15),
            (-15, -37),
            (15, -37),
            (37, -15),
        ][i];
        s.x[i] = (s.attractor_x + dx).clamp(0, WORLD_MAX_X);
        s.y[i] = (s.attractor_y + dy).clamp(0, WORLD_MAX_Y);
        s.vx[i] = (-dy / 4).clamp(-SPEED, SPEED);
        s.vy[i] = (dx / 4).clamp(-SPEED, SPEED)
    }
}
fn nudge(s: &mut OrbitState) {
    let d = [(2, -1), (1, 2), (-2, 1), (-1, -2)][(s.tick_counter % 4) as usize];
    s.attractor_vx = (s.attractor_vx + d.0).clamp(-SPEED, SPEED);
    s.attractor_vy = (s.attractor_vy + d.1).clamp(-SPEED, SPEED)
}
fn reflect_particle(s: &mut OrbitState, i: usize) {
    bounce_axis(&mut s.x[i], &mut s.vx[i], WORLD_MAX_X);
    bounce_axis(&mut s.y[i], &mut s.vy[i], WORLD_MAX_Y);
}
fn reflect_attractor(s: &mut OrbitState) {
    bounce_axis(&mut s.attractor_x, &mut s.attractor_vx, WORLD_MAX_X);
    bounce_axis(&mut s.attractor_y, &mut s.attractor_vy, WORLD_MAX_Y);
}

#[cfg(test)]
mod tests;
