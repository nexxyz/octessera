use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behaviors::native_impl::config_items::{
    action_item, clear_grid_item, number_item, spawn_step_item,
};
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::grid_transitions::{
    activate_tiles, level_trigger_types, PlayedTiles,
};
use crate::behaviors::native_impl::state_codec::{array_items, capped_field};
use crate::behaviors::native_impl::tile_strength::lit_levels;
use crate::behaviors::{interval_due, BehaviorWorld};
use crate::grid::{grid_index, offset_tile, CARDINAL_OFFSETS, GRID_HEIGHT, GRID_WIDTH};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const THRESHOLD: i16 = 48;
const VISIBLE: i16 = 12;
const CLAMP: i16 = 127;
/// The swing that plays loudest.
const FULL_SWING: u8 = 112;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaveState {
    pub displacement: Vec<i16>,
    pub velocity: Vec<i16>,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(skip)]
    pub played: PlayedTiles,
    #[serde(rename = "dampingPct")]
    pub damping_pct: u8,
    #[serde(rename = "tensionPct")]
    pub tension_pct: u8,
    #[serde(rename = "impulseStrength")]
    pub impulse_strength: i16,
    #[serde(rename = "autoImpulseInterval")]
    pub auto_impulse_interval: u8,
    #[serde(rename = "spawnStep")]
    pub spawn_step: u8,
    #[serde(rename = "tickCounter", skip_serializing, skip_deserializing)]
    pub tick_counter: u64,
}

impl BehaviorWorld for WaveState {
    fn init(config: Value) -> Result<WaveState, String> {
        let seed_default = config
            .as_object()
            .map(|object| !object.contains_key("displacement") && !object.contains_key("velocity"))
            .unwrap_or(true);
        let mut state = state_from_config(&config);
        if seed_default
            && state.displacement.iter().all(|value| *value == 0)
            && state.velocity.iter().all(|value| *value == 0)
        {
            impulse(&mut state, grid_index(GRID_WIDTH / 2, GRID_HEIGHT / 2));
        }
        state.trigger_types = triggers(&state.displacement, &state.displacement, &[]);
        Ok(state)
    }

    fn restore(data: Value) -> Result<WaveState, String> {
        let mut state = state_from_config(&data);
        state.trigger_types = triggers(&state.displacement, &state.displacement, &[]);
        Ok(state)
    }

    fn on_input(
        mut state: WaveState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> WaveState {
        let lit_before = lit(&state.displacement);
        let previous = state.displacement.clone();
        let forced = match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let index = grid_index(x, y);
                impulse(&mut state, index);
                vec![index]
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "dropImpulse" =>
            {
                let index = grid_index(GRID_WIDTH / 2, GRID_HEIGHT / 2);
                impulse(&mut state, index);
                vec![index]
            }
            _ => return state,
        };
        state.trigger_types = triggers(&previous, &state.displacement, &forced);
        state.played.note_input(&lit_before);
        state
    }

    fn on_tick(mut state: WaveState, _context: &mut BehaviorContext) -> WaveState {
        let lit_start = lit(&state.displacement);
        let previous = state.displacement.clone();
        let mut next_displacement = state.displacement.clone();
        let mut next_velocity = state.velocity.clone();
        for y in 0..GRID_HEIGHT {
            for x in 0..GRID_WIDTH {
                let index = grid_index(x, y);
                let average = i32::from(neighbor_average(&state.displacement, x, y));
                let displacement = i32::from(state.displacement[index]);
                let keep = 100 - i32::from(state.damping_pct);
                let force = (average - displacement) * i32::from(state.tension_pct) / 100;
                let velocity = (i32::from(state.velocity[index]) + force) * keep / 100;
                let velocity = velocity.clamp(-i32::from(CLAMP), i32::from(CLAMP));
                next_velocity[index] = velocity as i16;
                next_displacement[index] = ((displacement + velocity) * keep / 100)
                    .clamp(-i32::from(CLAMP), i32::from(CLAMP))
                    as i16;
            }
        }
        state.displacement = next_displacement;
        state.velocity = next_velocity;
        let forced = if interval_due(
            state.tick_counter as usize,
            state.auto_impulse_interval.into(),
            state.spawn_step.into(),
        ) {
            impulse_on_dark_tile(&mut state, &lit_start)
        } else {
            vec![]
        };
        state.tick_counter = state.tick_counter.wrapping_add(1);
        state.trigger_types = triggers(&previous, &state.displacement, &forced);
        let lit_next = lit(&state.displacement);
        state
            .played
            .pair(&mut state.trigger_types, &lit_start, &lit_next);
        state
    }

    fn settle_inputs(state: &mut WaveState, lit: &[bool], played: bool) {
        state.played.settle_inputs(lit, played);
    }

    fn render_model(state: &WaveState) -> BehaviorRenderModel {
        let swings = state.displacement.iter().map(|v| v.unsigned_abs() as u8);
        let (tiles, intensities) = lit_levels(swings, VISIBLE as u8, FULL_SWING);
        BehaviorRenderModel {
            tiles,
            palette: crate::BehaviorRenderPalette {
                active: [180, 240, 255],
                inactive: crate::palette::BLACK,
                stable: [30, 90, 180],
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: Some(intensities),
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "dampingPct" => state.damping_pct = number as u8,
            "tensionPct" => state.tension_pct = number as u8,
            "impulseStrength" => state.impulse_strength = number as i16,
            "autoImpulseInterval" => state.auto_impulse_interval = number as u8,
            "spawnStep" => state.spawn_step = number as u8,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("dampingPct", "Damping", 0, 100, 1),
            number_item("tensionPct", "Tension", 0, 100, 1),
            number_item("impulseStrength", "Impulse Strength", 1, 127, 1),
            number_item("autoImpulseInterval", "Interval", 0, 64, 1),
            spawn_step_item("spawnStep", &[&["autoImpulseInterval"]]),
            action_item("dropImpulse", "Drop Impulse"),
            clear_grid_item(),
        ]
    }

    fn clear_grid(state: &mut Self) {
        let lit_before = lit(&state.displacement);
        let previous = state.displacement.clone();
        state.displacement.fill(0);
        state.velocity.fill(0);
        state.trigger_types = triggers(&previous, &state.displacement, &[]);
        state.played.note_input(&lit_before);
    }

    fn step_in_cycle(state: &Self) -> Option<(usize, usize)> {
        Some((
            state.tick_counter as usize,
            usize::from(state.auto_impulse_interval),
        ))
    }

    fn stand_at(state: &mut Self, step: usize) {
        state.tick_counter = step as u64;
    }
}

fn lit(displacement: &[i16]) -> Vec<bool> {
    displacement.iter().map(|v| v.abs() >= VISIBLE).collect()
}

/// Strikes a random tile that shows no swing and showed none when the tick began, so the impulse
/// always plays; with no such tile that impulse is skipped.
fn impulse_on_dark_tile(state: &mut WaveState, lit_start: &[bool]) -> Vec<usize> {
    let dark = (0..TILE_COUNT)
        .filter(|i| state.displacement[*i].abs() < VISIBLE && !lit_start[*i])
        .collect::<Vec<_>>();
    if dark.is_empty() {
        return vec![];
    }
    let index = dark[crate::behavior_random::rng().gen_range(0..dark.len())];
    impulse(state, index);
    vec![index]
}

fn state_from_config(config: &Value) -> WaveState {
    WaveState {
        displacement: normalize_values(array_items(config, "displacement").unwrap_or_default()),
        velocity: normalize_values(array_items(config, "velocity").unwrap_or_default()),
        trigger_types: Vec::new(),
        played: PlayedTiles::default(),
        damping_pct: capped_field(config, "dampingPct", 4, 100),
        tension_pct: capped_field(config, "tensionPct", 25, 100),
        impulse_strength: i16::from(capped_field(config, "impulseStrength", 80, 127).max(1)),
        auto_impulse_interval: capped_field(config, "autoImpulseInterval", 4, 64),
        spawn_step: capped_field(config, "spawnStep", 3, 63),
        tick_counter: 0,
    }
}

fn normalize_values(values: &[Value]) -> Vec<i16> {
    let mut normalized = values
        .iter()
        .map(|value| {
            value
                .as_i64()
                .unwrap_or(0)
                .clamp(i64::from(-CLAMP), i64::from(CLAMP)) as i16
        })
        .collect::<Vec<_>>();
    normalized.resize(TILE_COUNT, 0);
    normalized
}

/// Impulse Strength 1 reaches the visible threshold and 127 the full swing, so every strength
/// shows.
fn impulse(state: &mut WaveState, index: usize) {
    let strength = THRESHOLD + (state.impulse_strength - 1) * (CLAMP - THRESHOLD) / 126;
    state.displacement[index] = (state.displacement[index] + strength).clamp(-CLAMP, CLAMP);
    state.velocity[index] = strength / 2;
}

fn neighbor_average(values: &[i16], x: usize, y: usize) -> i16 {
    let mut sum = 0;
    for (dx, dy) in CARDINAL_OFFSETS {
        sum += values[offset_tile(x, y, dx, dy).unwrap_or(grid_index(x, y))];
    }
    sum / 4
}

/// A tile shows from `VISIBLE` either way and activates on swinging past `THRESHOLD`, so it plays
/// its Off when it goes dark, not while it still shows.
fn triggers(old: &[i16], next: &[i16], force_activate: &[usize]) -> Vec<TileTriggerType> {
    let level =
        |values: &[i16]| -> Vec<u8> { values.iter().map(|v| v.unsigned_abs() as u8).collect() };
    let mut triggers =
        level_trigger_types(&level(old), &level(next), VISIBLE as u8, THRESHOLD as u8);
    let shown: Vec<usize> = force_activate
        .iter()
        .copied()
        .filter(|i| next[*i].abs() >= VISIBLE)
        .collect();
    activate_tiles(&mut triggers, &shown);
    triggers
}

#[cfg(test)]
mod tests;
