use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behaviors::native_impl::config_items::{action_item, number_item};
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::{array_items, capped_field};
use crate::behaviors::BehaviorWorld;
use crate::grid::{cardinal_tiles, grid_index, GRID_HEIGHT, GRID_WIDTH};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KuramotoState {
    pub phases: Vec<u8>,
    pub frequencies: Vec<u8>,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "couplingPct")]
    pub coupling_pct: u8,
    #[serde(rename = "frequencySpread")]
    pub frequency_spread: u8,
    #[serde(rename = "jitterPct")]
    pub jitter_pct: u8,
}

impl BehaviorWorld for KuramotoState {
    fn init(config: Value) -> Result<KuramotoState, String> {
        let mut state = state_from_config(&config);
        state.trigger_types = trigger_types(&state.phases, &state.phases, &[], false);
        Ok(state)
    }

    fn restore(data: Value) -> Result<KuramotoState, String> {
        let mut state = state_from_config(&data);
        state.trigger_types = trigger_types(&state.phases, &state.phases, &[], false);
        Ok(state)
    }

    /// Leaves the step's triggers in place but for a pressed tile's Activate, so a wrap that
    /// landed past the flash window still deactivates at the next step; the step plays what the
    /// input changed on the grid.
    fn on_input(
        mut state: KuramotoState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> KuramotoState {
        match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                state.phases[grid_index(x, y)] = 255;
                state.trigger_types[grid_index(x, y)] = TileTriggerType::Activate;
                state
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "desyncPulse" =>
            {
                desync(&mut state);
                state
            }
            _ => state,
        }
    }

    fn on_tick(mut state: KuramotoState, _context: &mut BehaviorContext) -> KuramotoState {
        let old = state.phases.clone();
        let mut next = old.clone();
        for y in 0..GRID_HEIGHT {
            for x in 0..GRID_WIDTH {
                let index = grid_index(x, y);
                let correction =
                    neighbor_correction(&old, x, y) * i16::from(state.coupling_pct) / 100;
                let jitter = jitter(&state);
                let advance =
                    (i16::from(state.frequencies[index]) + correction + jitter).clamp(0, 255);
                next[index] = old[index].wrapping_add(advance as u8);
            }
        }
        state.trigger_types = trigger_types(&old, &next, &state.trigger_types, true);
        state.phases = next;
        state
    }

    fn render_model(state: &KuramotoState) -> BehaviorRenderModel {
        let visible = visible_tiles(&state.phases);
        BehaviorRenderModel {
            tiles: visible,
            palette: crate::BehaviorRenderPalette {
                active: [255, 255, 200],
                inactive: crate::palette::BLACK,
                stable: [120, 80, 255],
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: None,
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_u64().unwrap_or(0) as u8;
        match key {
            "couplingPct" => state.coupling_pct = number,
            "frequencySpread" => {
                state.frequency_spread = number;
                seed_frequencies(state, number);
            }
            "jitterPct" => state.jitter_pct = number,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("couplingPct", "Coupling", 0, 100, 1),
            number_item("frequencySpread", "Frequency Spread", 0, 32, 1),
            number_item("jitterPct", "Jitter", 0, 100, 1),
            action_item("desyncPulse", "Desync Pulse"),
        ]
    }
}

fn state_from_config(config: &Value) -> KuramotoState {
    let frequency_spread = capped_field(config, "frequencySpread", 10, 32);
    let mut state = KuramotoState {
        phases: normalize_values(array_items(config, "phases").unwrap_or_default(), 0),
        frequencies: normalize_values(array_items(config, "frequencies").unwrap_or_default(), 4),
        trigger_types: Vec::new(),
        coupling_pct: capped_field(config, "couplingPct", 10, 100),
        frequency_spread,
        jitter_pct: capped_field(config, "jitterPct", 20, 100),
    };
    if state.phases.iter().all(|phase| *phase == 0) {
        let mut rng = crate::behavior_random::rng();
        state.phases.iter_mut().for_each(|phase| *phase = rng.gen());
    }
    if state.frequencies.iter().all(|frequency| *frequency == 4) {
        seed_frequencies(&mut state, frequency_spread);
    }
    state
}

fn normalize_values(values: &[Value], default: u8) -> Vec<u8> {
    let mut normalized = values
        .iter()
        .map(|value| value.as_u64().unwrap_or(u64::from(default)).min(255) as u8)
        .collect::<Vec<_>>();
    normalized.resize(TILE_COUNT, default);
    normalized
}

fn seed_frequencies(state: &mut KuramotoState, spread: u8) {
    for index in 0..TILE_COUNT {
        let offset = ((index * 13 + index / GRID_WIDTH) % (usize::from(spread) + 1)) as u8;
        state.frequencies[index] = 4 + offset;
    }
}

fn neighbor_correction(phases: &[u8], x: usize, y: usize) -> i16 {
    let mut sum = 0;
    let mut count = 0;
    for index in cardinal_tiles(x, y) {
        sum += circular_diff(phases[grid_index(x, y)], phases[index]);
        count += 1;
    }
    if count == 0 {
        0
    } else {
        sum / count
    }
}

fn circular_diff(from: u8, to: u8) -> i16 {
    let diff = i16::from(to) - i16::from(from);
    if diff > 127 {
        diff - 256
    } else if diff < -128 {
        diff + 256
    } else {
        diff
    }
}

fn jitter(state: &KuramotoState) -> i16 {
    if state.jitter_pct == 0 {
        return 0;
    }
    let mut rng = crate::behavior_random::rng();
    if rng.gen_range(0..100) < state.jitter_pct {
        rng.gen_range(-2..=2)
    } else {
        0
    }
}

fn desync(state: &mut KuramotoState) {
    for index in 0..TILE_COUNT {
        state.phases[index] = state.phases[index].wrapping_add(((index * 29 + 17) % 97) as u8);
    }
}

fn visible_tiles(phases: &[u8]) -> Vec<bool> {
    phases
        .iter()
        .map(|phase| *phase >= 240 || *phase <= 12)
        .collect()
}

/// A wrap activates its tile, and a tile that showed or activated last step deactivates once it is
/// dark, so a wrap that lands past the flash window still ends its note on the next step.
fn trigger_types(
    old: &[u8],
    next: &[u8],
    previous: &[TileTriggerType],
    allow_wrap: bool,
) -> Vec<TileTriggerType> {
    let was_visible = visible_tiles(old);
    let visible = visible_tiles(next);
    (0..TILE_COUNT)
        .map(|index| {
            let sounding =
                was_visible[index] || previous.get(index) == Some(&TileTriggerType::Activate);
            if allow_wrap && next[index] < old[index] {
                TileTriggerType::Activate
            } else if visible[index] {
                TileTriggerType::Stable
            } else if sounding {
                TileTriggerType::Deactivate
            } else {
                TileTriggerType::None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
