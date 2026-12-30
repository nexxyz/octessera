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
use crate::grid::{cardinal_tiles, grid_index, GRID_HEIGHT, GRID_WIDTH};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const ACTIVATE: u8 = 96;
const VISIBLE: u8 = 8;
/// The amount of pigment that plays loudest.
const FULL_INK: u8 = 200;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InkState {
    pub ink: Vec<u8>,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(skip)]
    pub played: PlayedTiles,
    #[serde(rename = "diffusionPct")]
    pub diffusion_pct: u8,
    #[serde(rename = "fadePct")]
    pub fade_pct: u8,
    #[serde(rename = "dropStrength")]
    pub drop_strength: u8,
    #[serde(rename = "autoDropInterval")]
    pub auto_drop_interval: u8,
    #[serde(rename = "spawnStep")]
    pub spawn_step: u8,
    #[serde(rename = "tickCounter", skip_serializing, skip_deserializing)]
    pub tick_counter: u64,
}

impl BehaviorWorld for InkState {
    fn init(config: Value) -> Result<InkState, String> {
        let seed_default = config
            .as_object()
            .map(|object| !object.contains_key("ink"))
            .unwrap_or(true);
        let mut state = from_config(&config);
        if seed_default && state.ink.iter().all(|value| *value == 0) {
            drop_splash_at(&mut state, GRID_WIDTH / 2, GRID_HEIGHT / 2);
        }
        state.trigger_types = triggers(&state.ink, &state.ink, &[]);
        Ok(state)
    }

    fn restore(data: Value) -> Result<InkState, String> {
        let mut state = from_config(&data);
        state.trigger_types = triggers(&state.ink, &state.ink, &[]);
        Ok(state)
    }

    fn on_input(
        mut state: InkState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> InkState {
        let lit_before = lit(&state.ink);
        let previous = state.ink.clone();
        let forced = match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let index = grid_index(x, y);
                add_ink(&mut state, index);
                vec![index]
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "dropInk" =>
            {
                drop_splash(&mut state)
            }
            _ => return state,
        };
        state.trigger_types = triggers(&previous, &state.ink, &forced);
        state.played.note_input(&lit_before);
        state
    }

    fn on_tick(mut state: InkState, _context: &mut BehaviorContext) -> InkState {
        let lit_start = lit(&state.ink);
        let previous = state.ink.clone();
        let mut next = state.ink.clone();
        for y in 0..GRID_HEIGHT {
            for x in 0..GRID_WIDTH {
                let index = grid_index(x, y);
                let average = neighbor_average(&state.ink, x, y);
                let diffused = i16::from(state.ink[index])
                    + (average - i16::from(state.ink[index])) * i16::from(state.diffusion_pct)
                        / 100;
                let faded = diffused * (100 - i16::from(state.fade_pct)) / 100;
                next[index] = faded.clamp(0, 255) as u8;
            }
        }
        state.ink = next;
        let forced = if interval_due(
            state.tick_counter as usize,
            state.auto_drop_interval.into(),
            state.spawn_step.into(),
        ) {
            drop_on_dark_tile(&mut state, &lit_start)
        } else {
            vec![]
        };
        state.tick_counter = state.tick_counter.wrapping_add(1);
        state.trigger_types = triggers(&previous, &state.ink, &forced);
        let lit_next = lit(&state.ink);
        state
            .played
            .pair(&mut state.trigger_types, &lit_start, &lit_next);
        state
    }

    fn settle_inputs(state: &mut InkState, lit: &[bool], played: bool) {
        state.played.settle_inputs(lit, played);
    }

    fn render_model(state: &InkState) -> BehaviorRenderModel {
        let (tiles, intensities) = lit_levels(state.ink.iter().copied(), VISIBLE, FULL_INK);
        BehaviorRenderModel {
            tiles,
            palette: crate::BehaviorRenderPalette {
                active: [120, 80, 255],
                inactive: crate::palette::BLACK,
                stable: [40, 30, 140],
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: Some(intensities),
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "diffusionPct" => state.diffusion_pct = number as u8,
            "fadePct" => state.fade_pct = number as u8,
            "dropStrength" => state.drop_strength = number as u8,
            "autoDropInterval" => state.auto_drop_interval = number as u8,
            "spawnStep" => state.spawn_step = number as u8,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("diffusionPct", "Diffusion", 0, 100, 1),
            number_item("fadePct", "Fade", 0, 100, 1),
            number_item("dropStrength", "Drop Strength", 1, 255, 1),
            number_item("autoDropInterval", "Interval", 0, 64, 1),
            spawn_step_item("spawnStep", &[&["autoDropInterval"]]),
            action_item("dropInk", "Drop Ink"),
            clear_grid_item(),
        ]
    }

    fn clear_grid(state: &mut Self) {
        let lit_before = lit(&state.ink);
        let previous = state.ink.clone();
        state.ink.fill(0);
        state.trigger_types = triggers(&previous, &state.ink, &[]);
        state.played.note_input(&lit_before);
    }

    fn step_in_cycle(state: &Self) -> Option<(usize, usize)> {
        Some((
            state.tick_counter as usize,
            usize::from(state.auto_drop_interval),
        ))
    }

    fn stand_at(state: &mut Self, step: usize) {
        state.tick_counter = step as u64;
    }
}

fn lit(ink: &[u8]) -> Vec<bool> {
    ink.iter().map(|v| *v >= VISIBLE).collect()
}

fn from_config(config: &Value) -> InkState {
    InkState {
        ink: norm_ink(array_items(config, "ink").unwrap_or_default()),
        trigger_types: Vec::new(),
        played: PlayedTiles::default(),
        diffusion_pct: capped_field(config, "diffusionPct", 30, 100),
        fade_pct: capped_field(config, "fadePct", 5, 100),
        drop_strength: capped_field(config, "dropStrength", 180, 255).max(1),
        auto_drop_interval: capped_field(config, "autoDropInterval", 16, 64),
        spawn_step: capped_field(config, "spawnStep", 5, 63),
        tick_counter: 0,
    }
}

fn norm_ink(values: &[Value]) -> Vec<u8> {
    let mut values = values
        .iter()
        .map(|value| value.as_u64().unwrap_or(0).min(255) as u8)
        .collect::<Vec<_>>();
    values.resize(TILE_COUNT, 0);
    values
}

fn add_ink(state: &mut InkState, index: usize) {
    state.ink[index] = state.ink[index].saturating_add(drop_amount(state));
}

/// Drop Strength 1 is just visible and 255 a full drop, so every strength shows.
fn drop_amount(state: &InkState) -> u8 {
    let strength = u16::from(state.drop_strength.max(1));
    (u16::from(VISIBLE) + (strength - 1) * u16::from(u8::MAX - VISIBLE) / 254) as u8
}

fn drop_splash(state: &mut InkState) -> Vec<usize> {
    drop_splash_at(state, GRID_WIDTH / 2, GRID_HEIGHT / 2)
}

fn drop_splash_at(state: &mut InkState, x: usize, y: usize) -> Vec<usize> {
    let center = grid_index(x, y);
    let mut affected = vec![center];
    add_ink(state, center);
    for index in cardinal_tiles(x, y) {
        let amount = drop_amount(state) / 2;
        if amount >= VISIBLE {
            state.ink[index] = state.ink[index].saturating_add(amount);
            affected.push(index);
        }
    }
    affected
}

/// Drops on a random tile that shows no ink and showed none when the tick began, so the drop
/// always plays; with no such tile that drop is skipped.
fn drop_on_dark_tile(state: &mut InkState, lit_start: &[bool]) -> Vec<usize> {
    let dark = (0..TILE_COUNT)
        .filter(|i| state.ink[*i] < VISIBLE && !lit_start[*i])
        .collect::<Vec<_>>();
    if dark.is_empty() {
        return vec![];
    }
    let index = dark[crate::behavior_random::rng().gen_range(0..dark.len())];
    drop_splash_at(state, index % GRID_WIDTH, index / GRID_WIDTH)
}

fn neighbor_average(values: &[u8], x: usize, y: usize) -> i16 {
    let mut sum = 0;
    let mut count = 0;
    for index in cardinal_tiles(x, y) {
        sum += i16::from(values[index]);
        count += 1;
    }
    if count == 0 {
        i16::from(values[grid_index(x, y)])
    } else {
        sum / count
    }
}

fn triggers(previous: &[u8], next: &[u8], forced: &[usize]) -> Vec<TileTriggerType> {
    let mut triggers = level_trigger_types(previous, next, VISIBLE, ACTIVATE);
    activate_tiles(&mut triggers, forced);
    triggers
}

#[cfg(test)]
mod tests;
