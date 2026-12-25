use crate::behavior::{
    BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput, TileTriggerType,
};
use crate::behaviors::native_impl::config_items::number_item;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::{array_items, capped_field};
use crate::behaviors::native_impl::tile_strength::{default_intensities, strength_intensity};
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use rand::seq::SliceRandom;
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod simulation;

use simulation::{reseed_extinct, starter, triggers, triggers_from_tiles, ActorStep, StepBuffers};

pub(super) const EMPTY: u8 = 0;
pub(super) const GRASS: u8 = 1;
pub(super) const HERBIVORE: u8 = 2;
pub(super) const PREDATOR: u8 = 3;
/// The energy that would play loudest, in full stomachs, so a fed animal plays about the default.
const FULL_MEALS: f32 = 1.5;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PredatorPreyState {
    pub tiles: Vec<u8>,
    pub energy: Vec<u8>,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "grassGrowChancePct")]
    pub grass_grow_chance_pct: u8,
    #[serde(rename = "herbivoreReproducePct")]
    pub herbivore_reproduce_pct: u8,
    #[serde(rename = "predatorReproducePct")]
    pub predator_reproduce_pct: u8,
    #[serde(rename = "starveTicks")]
    pub starve_ticks: u8,
    /// Last step's kill-burst accents on tiles without an animal, which deactivate this step.
    #[serde(skip)]
    pub accents: Vec<usize>,
}

impl BehaviorWorld for PredatorPreyState {
    fn init(config: Value) -> Result<PredatorPreyState, String> {
        let mut state = from_config(&config);
        state.trigger_types = triggers(&state.tiles, &state.tiles, &[], &[]);
        Ok(state)
    }

    fn restore(data: Value) -> Result<PredatorPreyState, String> {
        let mut state = from_config(&data);
        state.trigger_types = state
            .tiles
            .iter()
            .map(|c| {
                if *c == EMPTY {
                    TileTriggerType::None
                } else {
                    TileTriggerType::Stable
                }
            })
            .collect();
        Ok(state)
    }

    fn on_input(
        mut state: PredatorPreyState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> PredatorPreyState {
        let prev = state.tiles.clone();
        match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let i = grid_index(x, y);
                state.tiles[i] = (state.tiles[i] + 1) % 4;
                state.energy[i] = if state.tiles[i] >= HERBIVORE {
                    state.starve_ticks
                } else {
                    0
                };
            }
            _ => return state,
        }
        state.trigger_types = triggers_from_tiles(&prev, &state.tiles);
        state
    }

    fn on_tick(mut state: PredatorPreyState, _context: &mut BehaviorContext) -> PredatorPreyState {
        let prev = state.tiles.clone();
        let prev_energy = state.energy.clone();
        let mut next = vec![EMPTY; TILE_COUNT];
        let mut energy = vec![0; TILE_COUNT];
        let mut reserved = vec![false; TILE_COUNT];
        let mut eaten = vec![false; TILE_COUNT];
        let mut bursts = Vec::new();
        let mut force_activate = Vec::new();
        for i in 0..TILE_COUNT {
            if prev[i] == GRASS {
                next[i] = GRASS;
            }
        }
        let mut buffers = StepBuffers {
            next: &mut next,
            energy: &mut energy,
            reserved: &mut reserved,
            eaten: &mut eaten,
            bursts: &mut bursts,
            force_activate: &mut force_activate,
        };
        let mut order = (0..TILE_COUNT).collect::<Vec<_>>();
        order.shuffle(&mut crate::behavior_random::rng());
        for &i in &order {
            if prev[i] == PREDATOR {
                let (x, y) = (i % GRID_WIDTH, i / GRID_WIDTH);
                ActorStep::Predator.act(x, y, &prev, &prev_energy, &mut buffers, &state);
            }
        }
        for &i in &order {
            if prev[i] == HERBIVORE && !buffers.eaten[i] {
                let (x, y) = (i % GRID_WIDTH, i / GRID_WIDTH);
                ActorStep::Herbivore.act(x, y, &prev, &prev_energy, &mut buffers, &state);
            }
        }
        let mut rng = crate::behavior_random::rng();
        for tile in next.iter_mut().take(TILE_COUNT) {
            if *tile == EMPTY && rng.gen_range(0..300) < u16::from(state.grass_grow_chance_pct) {
                *tile = GRASS;
            }
        }
        state.tiles = next;
        state.energy = energy;
        force_activate.extend(reseed_extinct(&mut state));
        state.trigger_types = triggers(&prev, &state.tiles, &bursts, &force_activate);
        let without_animal = |i: &usize| state.tiles[*i] < HERBIVORE;
        for i in state.accents.iter().filter(|i| without_animal(i)) {
            if state.trigger_types[*i] != TileTriggerType::Activate {
                state.trigger_types[*i] = TileTriggerType::Deactivate;
            }
        }
        state.accents = bursts.into_iter().filter(without_animal).collect();
        state
    }

    fn render_model(state: &PredatorPreyState) -> BehaviorRenderModel {
        let full = f32::from(state.starve_ticks) * FULL_MEALS;
        let mut intensities = default_intensities();
        let tiles = state
            .tiles
            .iter()
            .zip(&state.energy)
            .zip(&mut intensities)
            .map(|((tile, energy), intensity)| {
                if *energy > 0 {
                    *intensity = strength_intensity(f32::from(*energy), full);
                }
                *tile != EMPTY
            })
            .collect();
        BehaviorRenderModel {
            tiles,
            palette: crate::BehaviorRenderPalette {
                active: [255, 180, 80],
                inactive: crate::palette::BLACK,
                stable: crate::palette::GREEN,
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: Some(intensities),
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "grassGrowChancePct" => state.grass_grow_chance_pct = number as u8,
            "herbivoreReproducePct" => state.herbivore_reproduce_pct = number as u8,
            "predatorReproducePct" => state.predator_reproduce_pct = number as u8,
            "starveTicks" => state.starve_ticks = number as u8,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("grassGrowChancePct", "Grass Grow", 0, 100, 1),
            number_item("herbivoreReproducePct", "Herbiv. Repro", 0, 100, 1),
            number_item("predatorReproducePct", "Predator Repro", 0, 100, 1),
            number_item("starveTicks", "Starve Ticks", 1, 32, 1),
        ]
    }
}

/// The saved world, or the starter world when none is saved; an animal keeps at least one and at
/// most Starve Ticks of energy, every other tile none.
fn from_config(data: &Value) -> PredatorPreyState {
    let mut s = PredatorPreyState {
        tiles: norm_tiles(array_items(data, "tiles").unwrap_or_default()),
        energy: norm_energy(array_items(data, "energy").unwrap_or_default()),
        trigger_types: Vec::new(),
        grass_grow_chance_pct: capped_field(data, "grassGrowChancePct", 45, 100),
        herbivore_reproduce_pct: capped_field(data, "herbivoreReproducePct", 15, 100),
        predator_reproduce_pct: capped_field(data, "predatorReproducePct", 8, 100),
        starve_ticks: capped_field(data, "starveTicks", 8, 32).max(1),
        accents: Vec::new(),
    };
    for i in 0..TILE_COUNT {
        if s.tiles[i] < HERBIVORE {
            s.energy[i] = 0
        } else {
            s.energy[i] = s.energy[i].clamp(1, s.starve_ticks)
        }
    }
    if array_items(data, "tiles").is_none() {
        starter(&mut s);
    }
    s
}
fn norm_tiles(v: &[Value]) -> Vec<u8> {
    let mut o = v
        .iter()
        .map(|v| v.as_u64().unwrap_or(0).min(3) as u8)
        .collect::<Vec<_>>();
    o.resize(TILE_COUNT, EMPTY);
    o
}
fn norm_energy(v: &[Value]) -> Vec<u8> {
    let mut o = v
        .iter()
        .map(|v| v.as_u64().unwrap_or(0).min(u8::MAX.into()) as u8)
        .collect::<Vec<_>>();
    o.resize(TILE_COUNT, 0);
    o
}
#[cfg(test)]
mod tests;
