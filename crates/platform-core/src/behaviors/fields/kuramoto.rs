use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behaviors::native_impl::config_items::{action_item, number_item};
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::restore_trigger_types;
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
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

#[derive(Default, Deserialize)]
struct Config {
    phases: Option<Vec<Value>>,
    frequencies: Option<Vec<Value>>,
    #[serde(rename = "triggerTypes")]
    trigger_types: Option<Vec<TileTriggerType>>,
    #[serde(rename = "couplingPct")]
    coupling_pct: Option<Value>,
    #[serde(rename = "frequencySpread")]
    frequency_spread: Option<Value>,
    #[serde(rename = "jitterPct")]
    jitter_pct: Option<Value>,
}

impl BehaviorWorld for KuramotoState {
    fn init(config: Value) -> Result<KuramotoState, String> {
        let mut state = state_from_config(config);
        state.trigger_types = trigger_types(&state.phases, &state.phases, false);
        Ok(state)
    }

    fn restore(data: Value) -> Result<KuramotoState, String> {
        let mut state = state_from_config(data);
        state.trigger_types = trigger_types(&state.phases, &state.phases, false);
        Ok(state)
    }

    fn save(state: &KuramotoState) -> Result<Value, String> {
        let mut state = state.clone();
        normalize(&mut state);
        serde_json::to_value(state).map_err(|error| error.to_string())
    }

    fn on_input(
        mut state: KuramotoState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> KuramotoState {
        normalize(&mut state);
        let old = state.phases.clone();
        match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                state.phases[grid_index(x, y)] = 255;
                state.trigger_types = vec![TileTriggerType::None; TILE_COUNT];
                state.trigger_types[grid_index(x, y)] = TileTriggerType::Activate;
                state
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "desyncPulse" =>
            {
                desync(&mut state);
                state.trigger_types = trigger_types(&old, &state.phases, false);
                state
            }
            _ => state,
        }
    }

    fn on_tick(mut state: KuramotoState, _context: &mut BehaviorContext) -> KuramotoState {
        normalize(&mut state);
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
        state.trigger_types = trigger_types(&old, &next, true);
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
        }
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

fn state_from_config(config: Value) -> KuramotoState {
    let config: Config = serde_json::from_value(config).unwrap_or_default();
    let frequency_spread = number(config.frequency_spread, 10, 32);
    let mut state = KuramotoState {
        phases: normalize_values(config.phases.unwrap_or_default(), 0),
        frequencies: normalize_values(config.frequencies.unwrap_or_default(), 4),
        trigger_types: restore_trigger_types(config.trigger_types),
        coupling_pct: number(config.coupling_pct, 10, 100),
        frequency_spread,
        jitter_pct: number(config.jitter_pct, 20, 100),
    };
    if state.phases.iter().all(|phase| *phase == 0) {
        let mut rng = crate::behavior_random::rng();
        state.phases.iter_mut().for_each(|phase| *phase = rng.gen());
    }
    if state.frequencies.iter().all(|frequency| *frequency == 4) {
        seed_frequencies(&mut state, frequency_spread);
    }
    normalize(&mut state);
    state
}

fn normalize(state: &mut KuramotoState) {
    state.phases = normalize_values(
        state
            .phases
            .iter()
            .map(|phase| Value::from(*phase))
            .collect(),
        0,
    );
    state.frequencies = normalize_values(
        state
            .frequencies
            .iter()
            .map(|frequency| Value::from(*frequency))
            .collect(),
        4,
    );
    state.trigger_types = restore_trigger_types(Some(state.trigger_types.clone()));
    state.coupling_pct = state.coupling_pct.min(100);
    state.frequency_spread = state.frequency_spread.min(32);
    state.jitter_pct = state.jitter_pct.min(100);
}

fn normalize_values(values: Vec<Value>, default: u8) -> Vec<u8> {
    let mut normalized = values
        .into_iter()
        .map(|value| value.as_u64().unwrap_or(u64::from(default)).min(255) as u8)
        .collect::<Vec<_>>();
    normalized.resize(TILE_COUNT, default);
    normalized
}

fn number(value: Option<Value>, default: u8, max: u8) -> u8 {
    value
        .and_then(|value| value.as_u64())
        .map(|value| value.min(u64::from(max)) as u8)
        .unwrap_or(default)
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
    for (dx, dy) in [(0, 1), (1, 0), (0, -1), (-1, 0)] {
        if let (Some(nx), Some(ny)) = (x.checked_add_signed(dx), y.checked_add_signed(dy)) {
            if nx < GRID_WIDTH && ny < GRID_HEIGHT {
                sum += circular_diff(phases[grid_index(x, y)], phases[grid_index(nx, ny)]);
                count += 1;
            }
        }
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

fn trigger_types(old: &[u8], next: &[u8], allow_wrap: bool) -> Vec<TileTriggerType> {
    let visible = visible_tiles(next);
    (0..TILE_COUNT)
        .map(|index| {
            if allow_wrap && next[index] < old[index] {
                TileTriggerType::Activate
            } else if visible[index] {
                TileTriggerType::Stable
            } else {
                TileTriggerType::None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
