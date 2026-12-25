use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behavior_random::{dithered_pct, rng};
use crate::behaviors::native_impl::config_items::{action_item, number_item};
use crate::behaviors::native_impl::grid_transitions::trigger_types_from_tiles;
use crate::behaviors::native_impl::state_codec::{array_items, capped_field, field};
use crate::behaviors::particle_world::{
    bounce_axis, count_to_grow, occupied_tiles, particle_axis, speed_intensities, unplaced, UNIT,
    WORLD_MAX_X, WORLD_MAX_Y,
};
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const MAX_BOIDS: usize = 24;
const NEAR: i16 = 32;
const SPEED: i16 = 12;
/// The speed that plays loudest; a flock in full agreement along a diagonal passes it.
const FULL_SPEED: f32 = 14.0;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoidsState {
    pub x: Vec<i16>,
    pub y: Vec<i16>,
    pub vx: Vec<i16>,
    pub vy: Vec<i16>,
    #[serde(rename = "activeCount")]
    pub active_count: usize,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "separationPct")]
    pub separation_pct: u8,
    #[serde(rename = "alignmentPct")]
    pub alignment_pct: u8,
    #[serde(rename = "cohesionPct")]
    pub cohesion_pct: u8,
    #[serde(rename = "tickCounter", skip_serializing, skip_deserializing)]
    pub tick_counter: u64,
    /// The count asked for, which `activeCount` reaches on the next step after it is set.
    #[serde(rename = "flockSize")]
    pub flock_size: usize,
    /// The count set while it ran, or a saved count still to grow to, which its next step brings
    /// it to.
    #[serde(skip)]
    pub count_target: Option<usize>,
}

impl BehaviorWorld for BoidsState {
    fn init(config: Value) -> Result<BoidsState, String> {
        let mut s = from_config(&config);
        seed_if_empty(&mut s);
        s.trigger_types = trigger_types_from_tiles(&occupancy(&s), &occupancy(&s));
        Ok(s)
    }

    fn restore(data: Value) -> Result<BoidsState, String> {
        let mut s = from_config(&data);
        s.trigger_types = trigger_types_from_tiles(&occupancy(&s), &occupancy(&s));
        Ok(s)
    }

    fn on_input(
        mut state: BoidsState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> BoidsState {
        let prev = occupancy(&state);
        let force_activate = match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                place_boid(&mut state, x, y);
                grid_index(x, y)
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "scatterFlock" =>
            {
                scatter(&mut state);
                state.trigger_types = trigger_types_from_tiles(&prev, &prev);
                return state;
            }
            _ => return state,
        };
        state.trigger_types = trigger_types_from_tiles(&prev, &occupancy(&state));
        state.trigger_types[force_activate] = TileTriggerType::Activate;
        state
    }

    fn on_tick(mut state: BoidsState, _context: &mut BehaviorContext) -> BoidsState {
        let prev_occ = occupancy(&state);
        if let Some(count) = state.count_target.take() {
            set_flock_size(&mut state, count);
        }
        let ox = state.x.clone();
        let oy = state.y.clone();
        let ovx = state.vx.clone();
        let ovy = state.vy.clone();
        for i in 0..state.active_count {
            let mut sx = 0;
            let mut sy = 0;
            let mut ax = 0;
            let mut ay = 0;
            let mut cx = 0;
            let mut cy = 0;
            let mut n = 0;
            for j in 0..state.active_count {
                if i == j {
                    continue;
                }
                let dx = ox[j] - ox[i];
                let dy = oy[j] - oy[i];
                if dx.abs() <= NEAR && dy.abs() <= NEAR {
                    n += 1;
                    sx -= dx.signum() * UNIT / (dx.abs() / UNIT + 1);
                    sy -= dy.signum() * UNIT / (dy.abs() / UNIT + 1);
                    ax += ovx[j];
                    ay += ovy[j];
                    cx += ox[j];
                    cy += oy[j];
                }
            }
            if n > 0 {
                ax = ax / n - ovx[i];
                ay = ay / n - ovy[i];
                cx = cx / n - ox[i];
                cy = cy / n - oy[i];
                let (separation, alignment) = (state.separation_pct, state.alignment_pct);
                let steer = |velocity: i16, apart: i16, along: i16, together: i16| {
                    (i32::from(velocity)
                        + i32::from(apart) * i32::from(separation) / 100
                        + i32::from(along) * i32::from(alignment) / 100
                        + i32::from(together))
                    .clamp(-i32::from(SPEED), i32::from(SPEED)) as i16
                };
                let pull = |salt| dithered_pct(state.cohesion_pct, 5, state.tick_counter, i, salt);
                state.vx[i] = steer(ovx[i], sx, ax, cx.signum() * pull(61));
                state.vy[i] = steer(ovy[i], sy, ay, cy.signum() * pull(67));
            }
            if state.vx[i] == 0 && state.vy[i] == 0 {
                let (hx, hy) = heading(i);
                state.vx[i] = hx;
                state.vy[i] = hy;
            }
            state.x[i] += state.vx[i];
            state.y[i] += state.vy[i];
            reflect(&mut state, i);
        }
        state.tick_counter = state.tick_counter.wrapping_add(1);
        state.trigger_types = trigger_types_from_tiles(&prev_occ, &occupancy(&state));
        state
    }

    fn render_model(state: &BoidsState) -> BehaviorRenderModel {
        let occ = occupancy(state);
        BehaviorRenderModel {
            tiles: occ,
            palette: crate::BehaviorRenderPalette {
                active: [255, 240, 160],
                inactive: crate::palette::BLACK,
                stable: [120, 200, 255],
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
            "separationPct" => state.separation_pct = number as u8,
            "alignmentPct" => state.alignment_pct = number as u8,
            "cohesionPct" => state.cohesion_pct = number as u8,
            "flockSize" => {
                state.flock_size = (number as usize).clamp(1, MAX_BOIDS);
                state.count_target = Some(state.flock_size);
            }
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("flockSize", "Flock Size", 1, 24, 1),
            number_item("separationPct", "Separation", 0, 100, 1),
            number_item("alignmentPct", "Alignment", 0, 100, 1),
            number_item("cohesionPct", "Cohesion", 0, 100, 1),
            action_item("scatterFlock", "Scatter Flock"),
        ]
    }

    fn reset_transport_phase(state: &mut Self) {
        state.tick_counter = 0;
    }
}

fn from_config(v: &Value) -> BoidsState {
    let requested = num(field(v, "flockSize").or(field(v, "activeCount")), 12, 24);
    let (active_count, count_target) = count_to_grow(v, usize::from(requested));
    let mut s = BoidsState {
        x: particle_axis(array_items(v, "x"), 0, 0, WORLD_MAX_X, MAX_BOIDS),
        y: particle_axis(array_items(v, "y"), 0, 0, WORLD_MAX_Y, MAX_BOIDS),
        vx: particle_axis(array_items(v, "vx"), 1, -SPEED, SPEED, MAX_BOIDS),
        vy: particle_axis(array_items(v, "vy"), 1, -SPEED, SPEED, MAX_BOIDS),
        active_count,
        flock_size: usize::from(requested),
        trigger_types: Vec::new(),
        separation_pct: capped_field(v, "separationPct", 45, 100),
        alignment_pct: capped_field(v, "alignmentPct", 35, 100),
        cohesion_pct: capped_field(v, "cohesionPct", 25, 100),
        tick_counter: 0,
        count_target,
    };
    for i in s.active_count..MAX_BOIDS {
        s.x[i] = 0;
        s.y[i] = 0;
        s.vx[i] = 1;
        s.vy[i] = 1
    }
    s
}
fn num(v: Option<&Value>, d: u8, max: u8) -> u8 {
    v.and_then(|v| v.as_u64())
        .map(|v| v.clamp(1, u64::from(max)) as u8)
        .unwrap_or(d)
}
fn occupancy(s: &BoidsState) -> Vec<bool> {
    occupied_tiles(&s.x, &s.y, s.active_count)
}
fn heading(i: usize) -> (i16, i16) {
    match i % 4 {
        0 => (4, 3),
        1 => (-4, 3),
        2 => (4, -3),
        _ => (-4, -3),
    }
}
fn seed_if_empty(s: &mut BoidsState) {
    if unplaced(&s.x, &s.y, s.active_count) {
        seed_flock(s)
    }
}
/// Gathers the flock in a loose block near the middle, each boid off on a random heading.
fn seed_flock(s: &mut BoidsState) {
    let mut rng = rng();
    s.active_count = s.active_count.clamp(1, MAX_BOIDS);
    for i in 0..s.active_count {
        let col = (i % 6) as i16;
        let row = (i / 6) as i16;
        s.x[i] = 48 + col * 5 + rng.gen_range(-2..=2);
        s.y[i] = 48 + row * 5 + rng.gen_range(-2..=2);
        let (hx, hy) = heading(rng.gen_range(0..4));
        s.vx[i] = hx;
        s.vy[i] = hy
    }
}
/// Brings a running flock to the Flock Size set while it ran: the newest boids leave, or new ones
/// join beside the flock's members, each on a random heading.
fn set_flock_size(s: &mut BoidsState, count: usize) {
    let count = count.clamp(1, MAX_BOIDS);
    let mut rng = rng();
    for i in s.active_count..count {
        let from = i % s.active_count;
        (s.x[i], s.y[i]) = (s.x[from], s.y[from]);
        (s.vx[i], s.vy[i]) = heading(rng.gen_range(0..4));
    }
    s.active_count = count;
}
fn scatter(s: &mut BoidsState) {
    let mut rng = rng();
    for i in 0..s.active_count {
        let (hx, hy) = heading(rng.gen_range(0..4));
        s.vx[i] = hx * 2;
        s.vy[i] = hy * 2
    }
}
/// Moves the boid nearest the press onto the pressed tile: the flock keeps its Flock Size.
fn place_boid(s: &mut BoidsState, x: usize, y: usize) {
    let px = x as i16 * UNIT;
    let py = y as i16 * UNIT;
    let slot = nearest(s, px, py);
    s.x[slot] = px;
    s.y[slot] = py;
    let (hx, hy) = heading(slot);
    s.vx[slot] = hx;
    s.vy[slot] = hy
}
fn nearest(s: &BoidsState, x: i16, y: i16) -> usize {
    (0..s.active_count)
        .min_by_key(|i| (s.x[*i] - x).abs() + (s.y[*i] - y).abs())
        .unwrap_or(0)
}
fn reflect(s: &mut BoidsState, i: usize) {
    bounce_axis(&mut s.x[i], &mut s.vx[i], WORLD_MAX_X);
    bounce_axis(&mut s.y[i], &mut s.vy[i], WORLD_MAX_Y);
}

#[cfg(test)]
mod tests;
