use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behaviors::native_impl::config_items::{
    action_item, clear_grid_item, number_item, spawn_step_item,
};
use crate::behaviors::native_impl::grid_transitions::{trigger_types_from_tiles, TILE_COUNT};
use crate::behaviors::native_impl::state_codec::{array_items, field, number_field};
use crate::behaviors::native_impl::tile_strength::{
    default_intensities, loudest_on_tile, strength_intensity,
};
use crate::behaviors::{interval_due, BehaviorWorld};
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const SUBSTEPS: i32 = 64;
const UNIT: i32 = 8;
const HARD_RADIUS_CAP: usize = 4;
/// The radius that plays loudest: only a bubble at the largest Max Radius comes near it.
const FULL_RADIUS: f32 = 4.5;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bubble {
    pub x: i32,
    pub y: i32,
    pub radius: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BubblesState {
    pub bubbles: Vec<Bubble>,
    pub tiles: Vec<bool>,
    #[serde(rename = "triggerTypes")]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(skip, default = "default_intensities")]
    pub intensities: [u8; TILE_COUNT],
    #[serde(rename = "minRadius")]
    pub min_radius: usize,
    #[serde(rename = "maxRadius")]
    pub max_radius: usize,
    #[serde(rename = "spawnInterval")]
    pub spawn_interval: usize,
    #[serde(rename = "spawnStep")]
    pub spawn_step: usize,
    #[serde(rename = "spawnCount")]
    pub spawn_count: usize,
    pub drift: i32,
    pub current: i32,
    pub buoyancy: i32,
    #[serde(rename = "maxBubbles")]
    pub max_bubbles: usize,
    #[serde(rename = "tickCounter", default, skip_serializing)]
    pub tick_counter: usize,
}

fn clamp_radius(value: usize) -> usize {
    value.clamp(1, HARD_RADIUS_CAP)
}

/// The radii bubbles span: Min and Max Radius as set, either way round, so a setting never
/// hides a value the row does not show.
fn radius_range(state: &BubblesState) -> (usize, usize) {
    (
        state.min_radius.min(state.max_radius),
        state.min_radius.max(state.max_radius),
    )
}

fn normalize(state: &mut BubblesState) {
    state.min_radius = clamp_radius(state.min_radius);
    state.max_radius = clamp_radius(state.max_radius);
    let (smallest, largest) = radius_range(state);
    state.spawn_interval = state.spawn_interval.min(30);
    state.spawn_step = state.spawn_step.min(63);
    state.spawn_count = state.spawn_count.clamp(1, 8);
    state.drift = state.drift.clamp(0, 8);
    state.current = state.current.clamp(-8, 8);
    state.buoyancy = state.buoyancy.clamp(1, 8);
    state.max_bubbles = state.max_bubbles.clamp(1, 64);
    for bubble in &mut state.bubbles {
        bubble.radius = bubble.radius.clamp(smallest, largest);
        bubble.x = bubble.x.clamp(0, (GRID_WIDTH as i32 - 1) * SUBSTEPS);
        bubble.y = bubble.y.clamp(
            0,
            (GRID_HEIGHT as i32 + HARD_RADIUS_CAP as i32 + 1) * SUBSTEPS,
        );
    }
    state.bubbles.retain(|bubble| !fully_above(bubble));
    state.bubbles.truncate(state.max_bubbles);
    if state.tiles.len() != TILE_COUNT {
        state.tiles = vec![false; TILE_COUNT];
    }
    if state.trigger_types.len() != TILE_COUNT {
        state.trigger_types = vec![TileTriggerType::None; TILE_COUNT];
    }
}

/// `bubbles` under the settings `data` holds, each unreadable one at its default, all fitted to
/// the menu's reach.
fn from_settings(data: &Value, bubbles: Vec<Bubble>) -> BubblesState {
    let count = |key, default| number_field(data, key, default, 0, u64::from(u32::MAX)) as usize;
    let signed = |key, default: i32| {
        field(data, key)
            .and_then(Value::as_i64)
            .map_or(default, |value| value.clamp(-64, 64) as i32)
    };
    let mut state = BubblesState {
        bubbles,
        tiles: vec![false; TILE_COUNT],
        trigger_types: vec![TileTriggerType::None; TILE_COUNT],
        intensities: default_intensities(),
        min_radius: count("minRadius", 1),
        max_radius: count("maxRadius", 3),
        spawn_interval: count("spawnInterval", 3),
        spawn_step: count("spawnStep", 0),
        spawn_count: count("spawnCount", 2),
        drift: signed("drift", 0),
        current: signed("current", 0),
        buoyancy: signed("buoyancy", 3),
        max_bubbles: count("maxBubbles", 24),
        tick_counter: 0,
    };
    normalize(&mut state);
    state
}

impl BehaviorWorld for BubblesState {
    fn init(config: Value) -> Result<BubblesState, String> {
        Ok(from_settings(&config, Vec::new()))
    }

    /// A saved world read field by field: an unreadable setting takes its default, an unreadable
    /// bubble is left out.
    fn restore(data: Value) -> Result<BubblesState, String> {
        let bubbles = array_items(&data, "bubbles")
            .unwrap_or_default()
            .iter()
            .filter_map(|bubble| Bubble::deserialize(bubble).ok())
            .collect();
        let mut state = from_settings(&data, bubbles);
        let (tiles, intensities) = render_tiles(&state.bubbles);
        state.intensities = intensities;
        state.trigger_types = trigger_types_from_tiles(&tiles, &tiles);
        state.tiles = tiles;
        Ok(state)
    }

    fn save(state: &BubblesState) -> Result<Value, String> {
        let mut next = state.clone();
        normalize(&mut next);
        (next.tiles, _) = render_tiles(&next.bubbles);
        next.trigger_types = trigger_types_from_tiles(&next.tiles, &next.tiles);
        serde_json::to_value(next).map_err(|error| error.to_string())
    }

    fn on_input(
        state: BubblesState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> BubblesState {
        let mut next = state.clone();
        match input {
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "addBubble" =>
            {
                spawn_one(&state, &mut next.bubbles)
            }
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let (x, y) = (x as i32 * SUBSTEPS, y as i32 * SUBSTEPS);
                if next.bubbles.len() < next.max_bubbles {
                    next.bubbles.push(Bubble {
                        x,
                        y,
                        radius: radius_range(&next).0,
                    });
                } else if let Some(bubble) = next
                    .bubbles
                    .iter_mut()
                    .min_by_key(|bubble| (bubble.x - x).abs() + (bubble.y - y).abs())
                {
                    (bubble.x, bubble.y) = (x, y);
                }
            }
            _ => return state,
        }
        with_rendered_tiles(next, &state.tiles)
    }

    fn on_tick(state: BubblesState, _context: &mut BehaviorContext) -> BubblesState {
        let tick_counter = state.tick_counter + 1;
        let mut rng = crate::behavior_random::rng();
        let mut bubbles = state.bubbles.clone();
        if interval_due(state.tick_counter, state.spawn_interval, state.spawn_step) {
            for _ in 0..state.spawn_count {
                spawn_one(&state, &mut bubbles);
            }
        }
        for bubble in &mut bubbles {
            let sway = rng.gen_range(-1..=1) * state.drift * UNIT;
            bubble.x = (bubble.x + state.current * UNIT + sway)
                .clamp(0, (GRID_WIDTH as i32 - 1) * SUBSTEPS);
            bubble.y += state.buoyancy * UNIT;
        }
        bubbles.retain(|bubble| !fully_above(bubble));
        merge_bubbles(&mut bubbles, radius_range(&state).1);
        let previous_tiles = state.tiles.clone();
        with_rendered_tiles(
            BubblesState {
                bubbles,
                tick_counter,
                ..state
            },
            &previous_tiles,
        )
    }

    fn render_model(state: &BubblesState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: state.tiles.clone(),
            palette: crate::BehaviorRenderPalette {
                active: crate::palette::WHITE,
                inactive: crate::palette::BLUE,
                stable: crate::palette::GRAY,
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: Some(state.intensities),
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "spawnInterval" => state.spawn_interval = number as usize,
            "spawnStep" => state.spawn_step = number as usize,
            "spawnCount" => state.spawn_count = number as usize,
            "minRadius" => state.min_radius = number as usize,
            "maxRadius" => state.max_radius = number as usize,
            "drift" => state.drift = number as i32,
            "current" => state.current = number as i32,
            "buoyancy" => state.buoyancy = number as i32,
            "maxBubbles" => state.max_bubbles = number as usize,
            _ => return false,
        }
        normalize(state);
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("spawnInterval", "Interval", 0, 30, 1),
            spawn_step_item("spawnStep", &[&["spawnInterval"]]),
            number_item("spawnCount", "Count", 1, 8, 1),
            number_item("minRadius", "Min Radius", 1, HARD_RADIUS_CAP as i32, 1),
            number_item("maxRadius", "Max Radius", 1, HARD_RADIUS_CAP as i32, 1),
            number_item("drift", "Drift", 0, 8, 1),
            number_item("current", "Current", -8, 8, 1),
            number_item("buoyancy", "Buoyancy", 1, 8, 1),
            number_item("maxBubbles", "Max Bubbles", 1, 64, 1),
            action_item("addBubble", "Add Bubble"),
            clear_grid_item(),
        ]
    }

    fn clear_grid(state: &mut Self) {
        state.bubbles.clear();
        let previous = std::mem::replace(&mut state.tiles, vec![false; TILE_COUNT]);
        state.trigger_types = trigger_types_from_tiles(&previous, &state.tiles);
    }

    fn step_in_cycle(state: &Self) -> Option<(usize, usize)> {
        Some((state.tick_counter, state.spawn_interval))
    }

    fn stand_at(state: &mut Self, step: usize) {
        state.tick_counter = step;
    }
}

fn random_bubble(state: &BubblesState) -> Bubble {
    let mut rng = crate::behavior_random::rng();
    Bubble {
        x: rng.gen_range(0..GRID_WIDTH) as i32 * SUBSTEPS,
        y: 0,
        radius: rng.gen_range(radius_range(state).0..=radius_range(state).1),
    }
}

fn spawn_one(state: &BubblesState, bubbles: &mut Vec<Bubble>) {
    if bubbles.len() < state.max_bubbles {
        bubbles.push(random_bubble(state));
    }
}

fn bubble_tiles(bubble: &Bubble) -> Vec<(usize, usize)> {
    let cx = (bubble.x + SUBSTEPS / 2) / SUBSTEPS;
    let cy = (bubble.y + SUBSTEPS / 2) / SUBSTEPS;
    let offsets: &[(i32, i32)] = match bubble.radius {
        1 => &[(0, 0)],
        2 => &[(0, 0), (-1, 0), (1, 0), (0, -1), (0, 1)],
        3 => &[(0, -1), (-1, 0), (1, 0), (0, 1)],
        _ => &[
            (-2, -2),
            (-1, -2),
            (0, -2),
            (1, -2),
            (2, -2),
            (-2, -1),
            (2, -1),
            (-2, 0),
            (2, 0),
            (-2, 1),
            (2, 1),
            (-2, 2),
            (-1, 2),
            (0, 2),
            (1, 2),
            (2, 2),
        ],
    };
    offsets
        .iter()
        .filter_map(|(dx, dy)| {
            let x = cx + dx;
            let y = cy + dy;
            (x >= 0 && x < GRID_WIDTH as i32 && y >= 0 && y < GRID_HEIGHT as i32)
                .then_some((x as usize, y as usize))
        })
        .collect()
}

fn touches(a: &Bubble, b: &Bubble) -> bool {
    let tiles_a = bubble_tiles(a);
    let tiles_b = bubble_tiles(b);
    tiles_a.iter().any(|(ax, ay)| {
        tiles_b
            .iter()
            .any(|(bx, by)| (*ax as i32 - *bx as i32).abs() + (*ay as i32 - *by as i32).abs() <= 1)
    })
}

fn merge_bubbles(bubbles: &mut Vec<Bubble>, max_radius: usize) {
    loop {
        let mut merged = false;
        'scan: for left in 0..bubbles.len() {
            for right in left + 1..bubbles.len() {
                if touches(&bubbles[left], &bubbles[right]) {
                    let a = bubbles[left].clone();
                    let b = bubbles[right].clone();
                    let weight = (a.radius + b.radius) as i32;
                    bubbles[left] = Bubble {
                        x: (a.x * a.radius as i32 + b.x * b.radius as i32) / weight,
                        y: (a.y * a.radius as i32 + b.y * b.radius as i32) / weight,
                        radius: (a.radius + b.radius).min(max_radius).min(HARD_RADIUS_CAP),
                    };
                    bubbles.remove(right);
                    merged = true;
                    break 'scan;
                }
            }
        }
        if !merged {
            break;
        }
    }
}

fn fully_above(bubble: &Bubble) -> bool {
    bubble_tiles(bubble).is_empty() && bubble.y / SUBSTEPS >= GRID_HEIGHT as i32
}

/// The tiles the bubbles are on, and each one's intensity by its largest bubble's radius.
fn render_tiles(bubbles: &[Bubble]) -> (Vec<bool>, [u8; TILE_COUNT]) {
    let mut tiles = vec![false; TILE_COUNT];
    let things = bubbles.iter().flat_map(|bubble| {
        let intensity = strength_intensity(bubble.radius as f32, FULL_RADIUS);
        let on_tiles = bubble_tiles(bubble).into_iter();
        on_tiles.map(move |(x, y)| (grid_index(x, y), intensity))
    });
    let intensities = loudest_on_tile(things.inspect(|(tile, _)| tiles[*tile] = true));
    (tiles, intensities)
}

fn with_rendered_tiles(mut state: BubblesState, previous_tiles: &[bool]) -> BubblesState {
    let (tiles, intensities) = render_tiles(&state.bubbles);
    let previous = if previous_tiles.len() == TILE_COUNT {
        previous_tiles.to_vec()
    } else {
        vec![false; TILE_COUNT]
    };
    state.trigger_types = trigger_types_from_tiles(&previous, &tiles);
    state.tiles = tiles;
    state.intensities = intensities;
    state
}

#[cfg(test)]
mod tests;
