use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behavior_random::{dithered_pct, rng};
use crate::behaviors::native_impl::config_items::{action_item, enum_item, number_item};
use crate::behaviors::native_impl::grid_transitions::{trigger_types_from_tiles, PlayedTiles};
use crate::behaviors::native_impl::state_codec::{array_items, capped_field, field, text_field};
use crate::behaviors::particle_world::{
    bounce_axis, count_to_grow, occupied_tiles, particle_axis, speed_intensities, unplaced,
    world_tile, UNIT, WORLD_MAX_X, WORLD_MAX_Y,
};
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const MAX_PARTICLES: usize = 16;
const SPEED: i16 = 14;
/// The speed that plays loudest, past the 20 a particle flung diagonally reaches, as most fly fast.
const FULL_SPEED: f32 = 26.0;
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
    #[serde(skip)]
    pub played: PlayedTiles,
    #[serde(rename = "attractionPct")]
    pub attraction_pct: u8,
    #[serde(rename = "orbitPct")]
    pub orbit_pct: u8,
    #[serde(rename = "repelMode")]
    pub repel_mode: String,
    #[serde(rename = "tickCounter", skip_serializing, skip_deserializing)]
    pub tick_counter: u64,
    /// The count asked for, which `activeCount` reaches on the next step after it is set.
    #[serde(rename = "particleCount")]
    pub particle_count: usize,
    /// The count set while it ran, or a saved count still to grow to, which its next step brings
    /// it to.
    #[serde(skip)]
    pub count_target: Option<usize>,
}

impl BehaviorWorld for OrbitState {
    fn init(config: Value) -> Result<OrbitState, String> {
        let mut s = from_config(&config);
        seed_if_empty(&mut s);
        s.trigger_types = triggers(&s, &s, None);
        Ok(s)
    }

    fn restore(data: Value) -> Result<OrbitState, String> {
        let mut s = from_config(&data);
        s.trigger_types = triggers(&s, &s, None);
        Ok(s)
    }

    fn on_input(mut state: OrbitState, input: DeviceInput, _: &mut BehaviorContext) -> OrbitState {
        let lit_before = lit_tiles(&state);
        let prev = state.clone();
        let mut force = None;
        match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                state.attractor_x = x as i16 * UNIT;
                state.attractor_y = y as i16 * UNIT;
                force = Some(grid_index(x, y));
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "nudgeAttractor" =>
            {
                nudge(&mut state)
            }
            _ => return state,
        }
        state.trigger_types = triggers(&prev, &state, force);
        state.played.note_input(&lit_before);
        state
    }

    fn on_tick(mut state: OrbitState, _: &mut BehaviorContext) -> OrbitState {
        let lit_start = lit_tiles(&state);
        let prev = state.clone();
        if let Some(count) = state.count_target.take() {
            set_particle_count(&mut state, count);
        }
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
        state.trigger_types = triggers(&prev, &state, None);
        let lit_next = lit_tiles(&state);
        state
            .played
            .pair(&mut state.trigger_types, &lit_start, &lit_next);
        state
    }

    fn settle_inputs(state: &mut OrbitState, lit: &[bool], played: bool) {
        state.played.settle_inputs(lit, played);
    }

    fn render_model(state: &OrbitState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: lit_tiles(state),
            palette: crate::BehaviorRenderPalette {
                active: [255, 210, 120],
                inactive: crate::palette::BLACK,
                stable: [140, 120, 255],
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: Some(speed_intensities(
                (&state.x, &state.y),
                (&state.vx, &state.vy),
                state.active_count,
                FULL_SPEED,
            )),
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "attractionPct" => state.attraction_pct = number as u8,
            "orbitPct" => state.orbit_pct = number as u8,
            "repelMode" => state.repel_mode = value.as_str().unwrap_or_default().into(),
            "particleCount" => {
                state.particle_count = (number as usize).clamp(1, MAX_PARTICLES);
                state.count_target = Some(state.particle_count);
            }
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("particleCount", "Particle Count", 1, 16, 1),
            number_item("attractionPct", "Attraction", 0, 100, 1),
            number_item("orbitPct", "Orbit", 0, 100, 1),
            enum_item("repelMode", "Repel Mode", REPEL),
            action_item("nudgeAttractor", "Nudge Attractor"),
        ]
    }

    fn reset_transport_phase(state: &mut Self) {
        state.tick_counter = 0;
    }
}

fn from_config(v: &Value) -> OrbitState {
    let requested = num(field(v, "particleCount").or(field(v, "activeCount")), 8, 16);
    let (active_count, count_target) = count_to_grow(v, usize::from(requested));
    let mut s = OrbitState {
        x: particle_axis(array_items(v, "x"), 0, 0, WORLD_MAX_X, MAX_PARTICLES),
        y: particle_axis(array_items(v, "y"), 0, 0, WORLD_MAX_Y, MAX_PARTICLES),
        vx: particle_axis(array_items(v, "vx"), 1, -SPEED, SPEED, MAX_PARTICLES),
        vy: particle_axis(array_items(v, "vy"), 1, -SPEED, SPEED, MAX_PARTICLES),
        attractor_x: val(
            field(v, "attractorX"),
            GRID_WIDTH as i16 * 8,
            0,
            WORLD_MAX_X,
        ),
        attractor_y: val(
            field(v, "attractorY"),
            GRID_HEIGHT as i16 * 8,
            0,
            WORLD_MAX_Y,
        ),
        attractor_vx: val(field(v, "attractorVx"), 3, -SPEED, SPEED),
        attractor_vy: val(field(v, "attractorVy"), 2, -SPEED, SPEED),
        active_count,
        particle_count: usize::from(requested),
        trigger_types: Vec::new(),
        played: PlayedTiles::default(),
        attraction_pct: capped_field(v, "attractionPct", 45, 100),
        orbit_pct: capped_field(v, "orbitPct", 55, 100),
        repel_mode: repel(text_field(v, "repelMode")),
        tick_counter: 0,
        count_target,
    };
    for i in s.active_count..MAX_PARTICLES {
        s.x[i] = 0;
        s.y[i] = 0;
        s.vx[i] = 1;
        s.vy[i] = 1
    }
    s
}
fn val(v: Option<&Value>, d: i16, min: i16, max: i16) -> i16 {
    v.and_then(|v| v.as_i64())
        .unwrap_or(i64::from(d))
        .clamp(i64::from(min), i64::from(max)) as i16
}
fn num(v: Option<&Value>, d: u8, max: u8) -> u8 {
    v.and_then(|v| v.as_u64())
        .map(|v| v.clamp(1, u64::from(max)) as u8)
        .unwrap_or(d)
}
fn repel(v: Option<&str>) -> String {
    match v {
        Some(mode) if REPEL.contains(&mode) => mode.into(),
        _ => "off".into(),
    }
}
fn attractor_tile(s: &OrbitState) -> usize {
    world_tile(s.attractor_x, s.attractor_y)
}
fn occupancy(s: &OrbitState) -> Vec<bool> {
    occupied_tiles(&s.x, &s.y, s.active_count)
}
fn lit_tiles(s: &OrbitState) -> Vec<bool> {
    let mut tiles = occupancy(s);
    tiles[attractor_tile(s)] = true;
    tiles
}
/// Particles activate the tiles they enter; a tile lit by the attractor alone is stable, and any
/// tile deactivates once nothing lights it.
fn triggers(p: &OrbitState, n: &OrbitState, force: Option<usize>) -> Vec<TileTriggerType> {
    let (lit_before, lit_now, particles) = (lit_tiles(p), lit_tiles(n), occupancy(n));
    let mut t = trigger_types_from_tiles(&occupancy(p), &particles);
    for (i, trigger) in t.iter_mut().enumerate() {
        if lit_now[i] && !particles[i] {
            *trigger = TileTriggerType::Stable;
        } else if lit_before[i] && !lit_now[i] {
            *trigger = TileTriggerType::Deactivate;
        }
    }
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
/// Puts the particles in a ring around the center, turned by a random step, and sends the
/// attractor off in a random diagonal.
fn reset_orbit(s: &mut OrbitState) {
    let mut rng = rng();
    let turn = rng.gen_range(0..8);
    s.attractor_x = 64;
    s.attractor_y = 64;
    s.attractor_vx = if rng.gen() { 3 } else { -3 };
    s.attractor_vy = if rng.gen() { 2 } else { -2 };
    for i in 0..s.active_count {
        let slot = i / 8 * 8 + (i % 8 + turn) % 8;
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
        ][slot];
        s.x[i] = (s.attractor_x + dx).clamp(0, WORLD_MAX_X);
        s.y[i] = (s.attractor_y + dy).clamp(0, WORLD_MAX_Y);
        s.vx[i] = (-dy / 4).clamp(-SPEED, SPEED);
        s.vy[i] = (dx / 4).clamp(-SPEED, SPEED)
    }
}
/// Brings a running orbit to the Particle Count set while it ran: the newest particles leave, or
/// new ones join at a member's place, swinging the other way round it.
fn set_particle_count(s: &mut OrbitState, count: usize) {
    let count = count.clamp(1, MAX_PARTICLES);
    for i in s.active_count..count {
        let from = i % s.active_count;
        (s.x[i], s.y[i]) = (s.x[from], s.y[from]);
        (s.vx[i], s.vy[i]) = (-s.vx[from], -s.vy[from]);
    }
    s.active_count = count;
}
fn nudge(s: &mut OrbitState) {
    let d = [(2, -1), (1, 2), (-2, 1), (-1, -2)][rng().gen_range(0..4)];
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
