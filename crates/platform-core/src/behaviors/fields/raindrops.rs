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
use crate::behaviors::native_impl::tile_strength::{default_intensities, strength_intensity};
use crate::behaviors::{interval_due, BehaviorWorld};
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use crate::DEFAULT_TILE_INTENSITY;
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DropTile {
    pub x: usize,
    pub y: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ring {
    pub ox: usize,
    pub oy: usize,
    pub radius: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaindropsState {
    pub drops: Vec<DropTile>,
    pub rings: Vec<Ring>,
    pub tiles: Vec<bool>,
    #[serde(rename = "triggerTypes")]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(skip, default = "default_intensities")]
    pub intensities: [u8; TILE_COUNT],
    #[serde(rename = "autoDropInterval")]
    pub auto_drop_interval: usize,
    #[serde(rename = "splashRadius")]
    pub splash_radius: usize,
    #[serde(rename = "spawnStep")]
    pub spawn_step: usize,
    #[serde(rename = "tickCounter", skip_serializing, skip_deserializing)]
    pub tick_counter: usize,
}

const MAX_SPLASH_RADIUS: usize = 12;
/// How far a ripple carries before it is at its weakest.
const RIPPLE_REACH: f32 = 10.0;

impl BehaviorWorld for RaindropsState {
    fn init(config: Value) -> Result<RaindropsState, String> {
        Ok(from_value(&config))
    }

    fn restore(data: Value) -> Result<RaindropsState, String> {
        Ok(from_value(&data))
    }

    fn on_input(
        state: RaindropsState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> RaindropsState {
        let mut next = state.clone();
        let pressed = match input {
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "dropNow" =>
            {
                drop_from_top(
                    &mut next,
                    crate::behavior_random::rng().gen_range(0..GRID_WIDTH),
                );
                None
            }
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y == 0 => {
                drop_from_top(&mut next, x);
                Some(grid_index(x, y))
            }
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                next.rings.push(Ring {
                    ox: x,
                    oy: y,
                    radius: 0,
                });
                Some(grid_index(x, y))
            }
            _ => return state,
        };
        if let Some(index) = pressed {
            next.tiles[index] = true;
            next.intensities[index] = DEFAULT_TILE_INTENSITY;
        }
        next.trigger_types = trigger_types_from_tiles(&state.tiles, &next.tiles);
        if let Some(index) = pressed {
            next.trigger_types[index] = TileTriggerType::Activate;
        }
        next
    }

    fn on_tick(state: RaindropsState, _context: &mut BehaviorContext) -> RaindropsState {
        let tick_counter = state.tick_counter + 1;
        let mut rings = state
            .rings
            .iter()
            .map(|ring| Ring {
                radius: ring.radius + 1,
                ..ring.clone()
            })
            .filter(|ring| ring.radius <= state.splash_radius)
            .collect::<Vec<_>>();
        let mut drops = Vec::new();
        for drop in &state.drops {
            if drop.y == 0 {
                if state.splash_radius > 0 {
                    rings.push(Ring {
                        ox: drop.x,
                        oy: 0,
                        radius: 0,
                    });
                }
            } else {
                drops.push(DropTile {
                    x: drop.x,
                    y: drop.y - 1,
                });
            }
        }
        if interval_due(
            state.tick_counter,
            state.auto_drop_interval,
            state.spawn_step,
        ) {
            let mut rng = crate::behavior_random::rng();
            drops.push(DropTile {
                x: rng.gen_range(0..GRID_WIDTH),
                y: GRID_HEIGHT - 1,
            });
        }
        let mut tiles = vec![false; TILE_COUNT];
        for drop in &drops {
            tiles[grid_index(drop.x, drop.y)] = true;
        }
        let mut intensities = default_intensities();
        for ring in &rings {
            let intensity = strength_intensity(RIPPLE_REACH - ring.radius as f32, RIPPLE_REACH);
            for y in 0..GRID_HEIGHT {
                for x in 0..GRID_WIDTH {
                    if in_ring(x, y, ring.ox, ring.oy, ring.radius) {
                        let index = grid_index(x, y);
                        intensities[index] = if tiles[index] {
                            intensities[index].max(intensity)
                        } else {
                            intensity
                        };
                        tiles[index] = true;
                    }
                }
            }
        }
        let trigger_types = trigger_types_from_tiles(&state.tiles, &tiles);
        RaindropsState {
            drops,
            rings,
            tiles,
            trigger_types,
            intensities,
            tick_counter,
            ..state
        }
    }

    fn render_model(state: &RaindropsState) -> BehaviorRenderModel {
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
            "autoDropInterval" => state.auto_drop_interval = number as usize,
            "spawnStep" => state.spawn_step = number as usize,
            "splashRadius" => state.splash_radius = number as usize,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("autoDropInterval", "Interval", 0, 20, 1),
            spawn_step_item("spawnStep", &[&["autoDropInterval"]]),
            number_item(
                "splashRadius",
                "Splash Radius",
                0,
                MAX_SPLASH_RADIUS as i32,
                1,
            ),
            action_item("dropNow", "Drop Now"),
            clear_grid_item(),
        ]
    }

    fn clear_grid(state: &mut Self) {
        state.drops.clear();
        state.rings.clear();
        let previous = std::mem::replace(&mut state.tiles, vec![false; TILE_COUNT]);
        state.trigger_types = trigger_types_from_tiles(&previous, &state.tiles);
    }

    fn step_in_cycle(state: &Self) -> Option<(usize, usize)> {
        Some((state.tick_counter, state.auto_drop_interval))
    }

    fn stand_at(state: &mut Self, step: usize) {
        state.tick_counter = step;
    }
}

/// A config or saved state read field by field and fitted to the grid: off-grid or unreadable
/// drops and rings are left out, ring radii and settings clamped to the menu's reach, and the
/// unsaved step count starts at 0.
fn from_value(data: &Value) -> RaindropsState {
    let mut tiles = array_items(data, "tiles")
        .unwrap_or_default()
        .iter()
        .map(|tile| tile.as_bool().unwrap_or(false))
        .collect::<Vec<_>>();
    tiles.resize(TILE_COUNT, false);
    RaindropsState {
        drops: array_items(data, "drops")
            .unwrap_or_default()
            .iter()
            .filter_map(|drop| DropTile::deserialize(drop).ok())
            .filter(|drop| drop.x < GRID_WIDTH && drop.y < GRID_HEIGHT)
            .collect(),
        rings: array_items(data, "rings")
            .unwrap_or_default()
            .iter()
            .filter_map(|ring| Ring::deserialize(ring).ok())
            .filter(|ring| ring.ox < GRID_WIDTH && ring.oy < GRID_HEIGHT)
            .map(|ring| Ring {
                radius: ring.radius.min(MAX_SPLASH_RADIUS),
                ..ring
            })
            .collect(),
        tiles,
        trigger_types: restore_trigger_values(array_items(data, "triggerTypes")),
        intensities: default_intensities(),
        auto_drop_interval: number_field(data, "autoDropInterval", 3, 0, 20) as usize,
        splash_radius: number_field(data, "splashRadius", 6, 0, MAX_SPLASH_RADIUS as u64) as usize,
        spawn_step: number_field(data, "spawnStep", 0, 0, 63) as usize,
        tick_counter: 0,
    }
}

/// A drop that starts on the top row of column `x` and shows there at once.
fn drop_from_top(state: &mut RaindropsState, x: usize) {
    state.drops.push(DropTile {
        x,
        y: GRID_HEIGHT - 1,
    });
    let index = grid_index(x, GRID_HEIGHT - 1);
    state.tiles[index] = true;
    state.intensities[index] = DEFAULT_TILE_INTENSITY;
}

fn in_ring(cx: usize, cy: usize, ox: usize, oy: usize, r: usize) -> bool {
    let dx = cx as isize - ox as isize;
    let dy = cy as isize - oy as isize;
    (((dx * dx + dy * dy) as f32).sqrt() - r as f32).abs() < 0.6
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_off_the_bottom_row_lights_its_tile_and_splashes_from_it() {
        let mut context = BehaviorContext::default();
        let state = RaindropsState::init(serde_json::json!({ "autoDropInterval": 20 })).unwrap();
        let index = grid_index(2, 4);
        let pressed =
            RaindropsState::on_input(state, DeviceInput::GridPress { x: 2, y: 4 }, &mut context);
        assert!(pressed.tiles[index]);
        assert_eq!(pressed.trigger_types[index], TileTriggerType::Activate);
        let splashed = RaindropsState::on_tick(pressed, &mut context);
        assert!(!splashed.tiles[index]);
        assert!(splashed.tiles[grid_index(3, 4)]);
    }

    #[test]
    fn init_reads_spawn_step_from_config() {
        let state = RaindropsState::init(serde_json::json!({ "spawnStep": 7 })).unwrap();
        assert_eq!(state.spawn_step, 7);
        let state = RaindropsState::init(serde_json::json!({ "spawnStep": 999 })).unwrap();
        assert_eq!(state.spawn_step, 63);
    }

    #[test]
    fn a_saved_state_loads_field_by_field_clamped_and_saves_back_unchanged() {
        let mut context = BehaviorContext::new();
        let state = RaindropsState::init(serde_json::json!({ "splashRadius": 3 })).unwrap();
        let state =
            RaindropsState::on_input(state, DeviceInput::GridPress { x: 2, y: 4 }, &mut context);
        let state = RaindropsState::on_tick(state, &mut context);
        let saved = RaindropsState::save(&state).unwrap();
        let restored = RaindropsState::restore(saved.clone()).unwrap();
        assert_eq!(RaindropsState::save(&restored).unwrap(), saved);

        let mut edited = saved.clone();
        edited["drops"] = serde_json::json!("x");
        edited["autoDropInterval"] = serde_json::json!(999);
        edited["splashRadius"] = serde_json::json!(999);
        edited["tickCounter"] = serde_json::json!(u64::MAX);
        let restored = RaindropsState::restore(edited).unwrap();
        assert_eq!(restored.rings, state.rings);
        assert_eq!(restored.tiles, state.tiles);
        assert_eq!(
            (restored.auto_drop_interval, restored.splash_radius),
            (20, 12)
        );
        assert_eq!(restored.tick_counter, 0);
        RaindropsState::on_tick(restored, &mut context);
    }

    #[test]
    fn drop_falls_lands_and_splash_radius_controls_ring_creation() {
        let mut context = BehaviorContext::new();
        let state =
            RaindropsState::init(serde_json::json!({ "autoDropInterval": 0, "splashRadius": 2 }))
                .unwrap();
        let state =
            RaindropsState::on_input(state, DeviceInput::GridPress { x: 2, y: 0 }, &mut context);
        let top = grid_index(2, GRID_HEIGHT - 1);
        let bottom = grid_index(2, 0);
        assert!(state.tiles[top] && state.tiles[bottom]);
        assert_eq!(state.trigger_types[top], TileTriggerType::Activate);
        assert_eq!(state.trigger_types[bottom], TileTriggerType::Activate);
        let ticked = RaindropsState::on_tick(state, &mut context);
        assert_eq!(ticked.trigger_types[top], TileTriggerType::Deactivate);
        assert_eq!(ticked.trigger_types[bottom], TileTriggerType::Deactivate);
        assert_eq!(
            ticked.drops[0],
            DropTile {
                x: 2,
                y: GRID_HEIGHT - 2
            }
        );
        assert!(ticked.tiles[grid_index(2, GRID_HEIGHT - 2)]);

        let mut landing =
            RaindropsState::init(serde_json::json!({ "autoDropInterval": 0, "splashRadius": 2 }))
                .unwrap();
        landing.drops.push(DropTile { x: 2, y: 0 });
        let landed = RaindropsState::on_tick(landing, &mut context);
        assert!(landed.drops.is_empty());
        assert_eq!(landed.rings.len(), 1);
        assert_eq!(landed.rings[0].oy, 0);

        let mut no_ring =
            RaindropsState::init(serde_json::json!({ "autoDropInterval": 0, "splashRadius": 0 }))
                .unwrap();
        no_ring.drops.push(DropTile { x: 2, y: 0 });
        assert!(RaindropsState::on_tick(no_ring, &mut context)
            .rings
            .is_empty());
    }

    #[test]
    fn drop_now_shows_its_drop_on_the_top_row_at_once() {
        let mut context = BehaviorContext::new();
        let state = RaindropsState::init(serde_json::json!({ "autoDropInterval": 0 })).unwrap();
        let dropped = RaindropsState::on_input(
            state,
            DeviceInput::BehaviorAction(BehaviorActionInput {
                action_type: "dropNow".into(),
            }),
            &mut context,
        );
        let top = grid_index(dropped.drops[0].x, GRID_HEIGHT - 1);
        assert_eq!(dropped.drops[0].y, GRID_HEIGHT - 1);
        assert!(RaindropsState::render_model(&dropped).tiles[top]);
        assert_eq!(dropped.trigger_types[top], TileTriggerType::Activate);
    }

    #[test]
    fn auto_spawn_starts_at_top_and_falls_downward() {
        let mut context = BehaviorContext::new();
        let state =
            RaindropsState::init(serde_json::json!({ "autoDropInterval": 1, "splashRadius": 0 }))
                .unwrap();

        let first = RaindropsState::on_tick(state, &mut context);
        assert_eq!(
            first.drops[0],
            DropTile {
                x: first.drops[0].x,
                y: GRID_HEIGHT - 1
            }
        );

        let second = RaindropsState::on_tick(first, &mut context);
        assert_eq!(second.drops[0].y, GRID_HEIGHT - 2);
    }

    #[test]
    fn raindrops_ring_expands_and_render_config_match_contract() {
        let mut context = BehaviorContext::new();
        let state = RaindropsState::on_input(
            RaindropsState::init(serde_json::json!({ "autoDropInterval": 0 })).unwrap(),
            DeviceInput::GridPress { x: 3, y: 3 },
            &mut context,
        );
        let ticked = RaindropsState::on_tick(state, &mut context);
        assert_eq!(ticked.rings[0].radius, 1);
        let model = RaindropsState::render_model(&ticked);
        assert_eq!(model.trigger_types.as_ref().unwrap().len(), TILE_COUNT);
        assert_eq!(
            RaindropsState::config_menu()
                .iter()
                .map(|item| item.key.as_str())
                .collect::<Vec<_>>(),
            vec![
                "autoDropInterval",
                "spawnStep",
                "splashRadius",
                "dropNow",
                "clearGrid"
            ]
        );
    }

    #[test]
    fn a_ripple_plays_softer_the_further_it_has_run() {
        let mut context = BehaviorContext::new();
        let still = RaindropsState::init(serde_json::json!({ "autoDropInterval": 0 })).unwrap();
        let press = DeviceInput::GridPress { x: 1, y: 4 };
        let mut state = RaindropsState::on_input(still, press, &mut context);
        let played =
            |state: &RaindropsState, x| RaindropsState::render_model(state).tile_intensity(x, 4);
        assert_eq!(played(&state, 1), DEFAULT_TILE_INTENSITY);
        let ripple = [1, 2, 3].map(|radius| {
            state = RaindropsState::on_tick(state.clone(), &mut context);
            played(&state, 1 + radius)
        });
        assert_eq!(ripple, [119, 111, 102]);
    }
}
