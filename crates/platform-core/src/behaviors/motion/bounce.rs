use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behaviors::native_impl::config_items::{
    action_item, clear_grid_item, number_item, spawn_step_item,
};
use crate::behaviors::native_impl::grid_transitions::{trigger_types_from_tiles, TILE_COUNT};
use crate::behaviors::native_impl::state_codec::{
    array_items, number_field, restore_trigger_values,
};
use crate::behaviors::native_impl::tile_strength::{
    default_intensities, loudest_on_tile, strength_intensity,
};
use crate::behaviors::{interval_due, BehaviorWorld};
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The speed that plays loudest, in tiles a step, just past the fastest a dropped ball goes.
const FULL_SPEED: f32 = 1.45;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ball {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BounceState {
    pub balls: Vec<Ball>,
    pub tiles: Vec<bool>,
    #[serde(rename = "triggerTypes")]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(skip, default = "default_intensities")]
    pub intensities: [u8; TILE_COUNT],
    #[serde(rename = "maxBalls")]
    pub max_balls: usize,
    #[serde(rename = "spawnInterval")]
    pub spawn_interval: usize,
    #[serde(rename = "spawnStep")]
    pub spawn_step: usize,
    #[serde(rename = "tickCounter", default, skip_serializing)]
    pub tick_counter: usize,
}

fn random_ball_at(x: f32, y: f32) -> Ball {
    let mut rng = crate::behavior_random::rng();
    Ball {
        x,
        y,
        vx: rng.gen_range(-1.0..1.0),
        vy: rng.gen_range(-1.0..1.0),
    }
}

fn random_ball() -> Ball {
    let mut rng = crate::behavior_random::rng();
    random_ball_at(
        rng.gen_range(0..GRID_WIDTH) as f32,
        rng.gen_range(0..GRID_HEIGHT) as f32,
    )
}

impl BehaviorWorld for BounceState {
    /// A saved Bounce world read field by field and fitted to the grid, so a short or hand-edited
    /// save still plays: an unreadable setting takes its default, an unreadable ball is left out.
    fn restore(data: Value) -> Result<BounceState, String> {
        let balls = array_items(&data, "balls")
            .unwrap_or_default()
            .iter()
            .filter_map(|ball| Ball::deserialize(ball).ok())
            .collect();
        let mut tiles = array_items(&data, "tiles")
            .unwrap_or_default()
            .iter()
            .map(|tile| tile.as_bool().unwrap_or(false))
            .collect::<Vec<_>>();
        tiles.resize(TILE_COUNT, false);
        Ok(BounceState {
            tiles,
            trigger_types: restore_trigger_values(array_items(&data, "triggerTypes")),
            ..from_settings(&data, balls)
        })
    }

    fn init(config: Value) -> Result<BounceState, String> {
        let seed_default = config
            .as_object()
            .map(|object| !object.contains_key("balls") && !object.contains_key("tiles"))
            .unwrap_or(true);
        let balls = if seed_default {
            vec![Ball {
                x: 2.0,
                y: 2.0,
                vx: 0.75,
                vy: 0.5,
            }]
        } else {
            vec![]
        };
        Ok(from_settings(&config, balls))
    }

    fn on_input(
        state: BounceState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> BounceState {
        let mut next = state.clone();
        let full = next.balls.len() >= next.max_balls;
        match input {
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "addBall" && !full =>
            {
                next.balls.push(random_ball())
            }
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let ball = random_ball_at(x as f32, y as f32);
                match nearest_ball(&next.balls, x as f32, y as f32).filter(|_| full) {
                    Some(index) => next.balls[index] = ball,
                    None => next.balls.push(ball),
                }
            }
            _ => return state,
        };
        (next.tiles, next.intensities) = tiles_of(&next.balls);
        next.trigger_types = trigger_types_from_tiles(&state.tiles, &next.tiles);
        next
    }

    fn on_tick(state: BounceState, _context: &mut BehaviorContext) -> BounceState {
        let tick_counter = state.tick_counter + 1;
        let mut balls = state.balls.clone();
        balls.truncate(state.max_balls);
        if balls.len() < state.max_balls
            && interval_due(state.tick_counter, state.spawn_interval, state.spawn_step)
        {
            balls.push(scheduled_ball(balls.len()));
        }
        for ball in &mut balls {
            ball.x += ball.vx;
            ball.y += ball.vy;
            if ball.x < 0.0 {
                ball.x = -ball.x;
                ball.vx = -ball.vx;
            }
            if ball.x > (GRID_WIDTH - 1) as f32 {
                ball.x = 2.0 * (GRID_WIDTH - 1) as f32 - ball.x;
                ball.vx = -ball.vx;
            }
            if ball.y < 0.0 {
                ball.y = -ball.y;
                ball.vy = -ball.vy;
            }
            if ball.y > (GRID_HEIGHT - 1) as f32 {
                ball.y = 2.0 * (GRID_HEIGHT - 1) as f32 - ball.y;
                ball.vy = -ball.vy;
            }
        }
        let (tiles, intensities) = tiles_of(&balls);
        let trigger_types = trigger_types_from_tiles(&state.tiles, &tiles);
        BounceState {
            balls,
            tiles,
            intensities,
            trigger_types,
            tick_counter,
            ..state
        }
    }

    fn render_model(state: &BounceState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: state.tiles.clone(),
            palette: crate::BehaviorRenderPalette {
                active: crate::palette::WHITE,
                inactive: crate::palette::BLACK,
                stable: crate::palette::MAGENTA,
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: Some(state.intensities),
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "maxBalls" => state.max_balls = number as usize,
            "spawnInterval" => state.spawn_interval = number as usize,
            "spawnStep" => state.spawn_step = number as usize,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("spawnInterval", "Interval", 0, 30, 1),
            spawn_step_item("spawnStep", &[&["spawnInterval"]]),
            number_item("maxBalls", "Max Balls", 1, 100, 1),
            action_item("addBall", "Add Ball"),
            clear_grid_item(),
        ]
    }

    fn clear_grid(state: &mut Self) {
        state.balls.clear();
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

/// A dark world of `balls` with the settings `data` holds, each unreadable one at its default.
fn from_settings(data: &Value, balls: Vec<Ball>) -> BounceState {
    let setting = |key, default| number_field(data, key, default, 0, u64::from(u32::MAX)) as usize;
    BounceState {
        intensities: tiles_of(&balls).1,
        balls,
        tiles: vec![false; TILE_COUNT],
        trigger_types: vec![TileTriggerType::None; TILE_COUNT],
        max_balls: setting("maxBalls", 60),
        spawn_interval: setting("spawnInterval", 16),
        spawn_step: setting("spawnStep", 7).min(63),
        tick_counter: 0,
    }
}

/// The ball nearest `(x, y)`, none when there is no ball.
fn nearest_ball(balls: &[Ball], x: f32, y: f32) -> Option<usize> {
    (0..balls.len()).min_by(|a, b| {
        let distance = |i: &usize| (balls[*i].x - x).powi(2) + (balls[*i].y - y).powi(2);
        distance(a).total_cmp(&distance(b))
    })
}

/// The ball an Interval brings to a world of `balls` balls.
fn scheduled_ball(balls: usize) -> Ball {
    let starts = [
        Ball {
            x: 5.0,
            y: 5.0,
            vx: -0.5,
            vy: -0.7,
        },
        Ball {
            x: 1.0,
            y: 1.0,
            vx: 0.5,
            vy: 0.75,
        },
        Ball {
            x: 6.0,
            y: 2.0,
            vx: -0.75,
            vy: 0.5,
        },
        Ball {
            x: 2.0,
            y: 6.0,
            vx: 0.6,
            vy: -0.5,
        },
    ];
    starts[balls % starts.len()].clone()
}

#[cfg(test)]
mod tests;

/// The tiles the balls are on, and each one's intensity by its fastest ball.
fn tiles_of(balls: &[Ball]) -> (Vec<bool>, [u8; TILE_COUNT]) {
    let mut tiles = vec![false; TILE_COUNT];
    let intensities = loudest_on_tile(balls.iter().map(|ball| {
        let x = (ball.x.round() as isize).clamp(0, GRID_WIDTH as isize - 1) as usize;
        let y = (ball.y.round() as isize).clamp(0, GRID_HEIGHT as isize - 1) as usize;
        let tile = grid_index(x, y);
        tiles[tile] = true;
        let speed = (ball.vx * ball.vx + ball.vy * ball.vy).sqrt();
        (tile, strength_intensity(speed, FULL_SPEED))
    }));
    (tiles, intensities)
}
