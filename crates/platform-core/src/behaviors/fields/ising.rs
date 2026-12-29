use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behaviors::native_impl::config_items::{action_item, number_item};
use crate::behaviors::native_impl::grid_transitions::lit_trigger_types;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::{array_items, capped_field, field};
use crate::behaviors::BehaviorWorld;
use crate::grid::{cardinal_tiles, grid_index, GRID_HEIGHT, GRID_WIDTH};
use rand::{Rng, RngCore};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Energies and temperatures count in 1/200 of one agreeing neighbor, so every setting is a whole
/// number and the flip odds come out the same on every platform.
const UNITS_PER_NEIGHBOR: i32 = 200;
/// Temperature 0 is absolute zero. 1 is just over one neighbor hot, the coldest at which the
/// field still stirs instead of ordering into one full domain, and each step adds 11 units up to
/// about 6.5 neighbors at 100; the 2D Ising critical point (about 2.27) sits near 24.
fn temperature_units(pct: u8) -> i32 {
    match pct {
        0 => 0,
        pct => 197 + i32::from(pct) * 11,
    }
}
/// Field Strength 100 is three quarters of a neighbor: a strong pull that still leaves room for
/// domains.
const FIELD_UNITS_AT_FULL: i32 = 150;

/// The Metropolis odds of a flip that costs `energy`, as a threshold for a `u32` roll: certain when
/// it frees energy, never at temperature 0, otherwise `exp(-energy / temperature)`, at most a half
/// so a hot grid does not strobe. The exponential is built from multiplications only, so it is
/// bit-exact everywhere.
fn flip_threshold(energy: i32, temperature: i32) -> u32 {
    if energy < 0 {
        return u32::MAX;
    }
    if temperature == 0 {
        return 0;
    }
    let mut odds = 1.0 - f64::from(energy) / f64::from(temperature) / 1_048_576.0;
    if odds <= 0.0 {
        return 0;
    }
    for _ in 0..20 {
        odds *= odds;
    }
    (odds.min(0.5) * 4_294_967_296.0) as u32
}

/// Noise rises almost one for one at low values and eases into flipping half the visited spins at
/// 100, so full noise is restless rather than a strobe.
fn noise_threshold(pct: u32) -> u32 {
    let pct = pct.min(100);
    pct_threshold(pct * (200 - pct) / 200)
}

fn pct_threshold(pct: u32) -> u32 {
    (u64::from(pct.min(100)) * u64::from(u32::MAX) / 100) as u32
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IsingState {
    pub spins: Vec<i8>,
    #[serde(rename = "fieldSign")]
    pub field_sign: i8,
    #[serde(rename = "heatTicks", skip_serializing, skip_deserializing)]
    pub heat_ticks: u8,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "temperaturePct")]
    pub temperature_pct: u8,
    #[serde(rename = "fieldStrengthPct")]
    pub field_strength_pct: u8,
    #[serde(rename = "noisePct")]
    pub noise_pct: u8,
    #[serde(rename = "tickCounter", skip_serializing, skip_deserializing)]
    pub tick_counter: u64,
}

impl BehaviorWorld for IsingState {
    fn action_setting_keys() -> &'static [&'static str] {
        &["fieldSign"]
    }

    fn init(config: Value) -> Result<IsingState, String> {
        let mut s = from_config(&config);
        s.trigger_types = triggers(&s.spins, &s.spins);
        Ok(s)
    }

    fn restore(data: Value) -> Result<IsingState, String> {
        let mut s = from_config(&data);
        s.trigger_types = triggers(&s.spins, &s.spins);
        Ok(s)
    }

    fn on_input(mut state: IsingState, input: DeviceInput, _: &mut BehaviorContext) -> IsingState {
        let prev = state.spins.clone();
        match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let i = grid_index(x, y);
                state.spins[i] *= -1;
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "heatPulse" =>
            {
                state.heat_ticks = 1;
                state.trigger_types = triggers(&state.spins, &state.spins);
                return state;
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "flipField" =>
            {
                state.field_sign *= -1;
                state.trigger_types = triggers(&state.spins, &state.spins);
                return state;
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "randomizeSpins" =>
            {
                randomize(&mut state)
            }
            _ => return state,
        }
        state.trigger_types = triggers(&prev, &state.spins);
        state
    }

    fn on_tick(mut state: IsingState, _: &mut BehaviorContext) -> IsingState {
        let prev = state.spins.clone();
        let mut next = prev.clone();
        let heat_bonus = if state.heat_ticks > 0 { 35 } else { 0 };
        let temperature = temperature_units(state.temperature_pct);
        let field =
            i32::from(state.field_sign) * i32::from(state.field_strength_pct) * FIELD_UNITS_AT_FULL
                / 100;
        let noise = noise_threshold(u32::from(state.noise_pct) + heat_bonus);
        let parity = (state.tick_counter % 2) as usize;
        let mut rng = crate::behavior_random::rng();
        for y in 0..GRID_HEIGHT {
            for x in 0..GRID_WIDTH {
                if (x + y) % 2 != parity {
                    continue;
                }
                let i = grid_index(x, y);
                let energy = 2
                    * i32::from(prev[i])
                    * (neighbor_sum(&prev, x, y) * UNITS_PER_NEIGHBOR + field);
                let accept = flip_threshold(energy, temperature);
                if rng.next_u32() < accept || rng.next_u32() < noise {
                    next[i] = -prev[i];
                }
            }
        }
        state.spins = next;
        state.tick_counter = state.tick_counter.wrapping_add(1);
        state.heat_ticks = state.heat_ticks.saturating_sub(1);
        state.trigger_types = triggers(&prev, &state.spins);
        state
    }

    fn render_model(state: &IsingState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: state.spins.iter().map(|s| *s > 0).collect(),
            palette: crate::BehaviorRenderPalette {
                active: [255, 220, 80],
                inactive: crate::palette::BLACK,
                stable: [80, 150, 255],
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: None,
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "temperaturePct" => state.temperature_pct = number as u8,
            "fieldStrengthPct" => state.field_strength_pct = number as u8,
            "noisePct" => state.noise_pct = number as u8,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("temperaturePct", "Temperature", 0, 100, 1),
            number_item("fieldStrengthPct", "Field Strength", 0, 100, 1),
            number_item("noisePct", "Noise", 0, 100, 1),
            action_item("heatPulse", "Heat Pulse"),
            action_item("flipField", "Flip Field"),
            action_item("randomizeSpins", "Seed Random"),
        ]
    }

    fn reset_transport_phase(state: &mut Self) {
        state.tick_counter = 0;
    }
}

fn from_config(data: &Value) -> IsingState {
    IsingState {
        spins: norm_spins(array_items(data, "spins").unwrap_or_default()),
        field_sign: sign(field(data, "fieldSign"), 1),
        heat_ticks: 0,
        trigger_types: Vec::new(),
        temperature_pct: capped_field(data, "temperaturePct", 24, 100),
        field_strength_pct: capped_field(data, "fieldStrengthPct", 5, 100),
        noise_pct: capped_field(data, "noisePct", 8, 100),
        tick_counter: 0,
    }
}

fn norm_spins(source: &[Value]) -> Vec<i8> {
    let mut out = Vec::with_capacity(TILE_COUNT);
    for i in 0..TILE_COUNT {
        let x = i % GRID_WIDTH;
        let y = i / GRID_WIDTH;
        let default = if (x + y + (x * y % 3)).is_multiple_of(2) {
            1
        } else {
            -1
        };
        let spin = source
            .get(i)
            .and_then(|v| v.as_i64())
            .map(|v| if v < 0 { -1 } else { 1 })
            .unwrap_or(default);
        out.push(spin)
    }
    out
}

fn sign(v: Option<&Value>, d: i8) -> i8 {
    v.and_then(|v| v.as_i64())
        .map(|v| if v < 0 { -1 } else { 1 })
        .unwrap_or(d)
}
fn neighbor_sum(spins: &[i8], x: usize, y: usize) -> i32 {
    let mut sum = 0;
    for index in cardinal_tiles(x, y) {
        sum += i32::from(spins[index])
    }
    sum
}
fn randomize(s: &mut IsingState) {
    let mut rng = crate::behavior_random::rng();
    for spin in &mut s.spins {
        *spin = if rng.gen_bool(0.5) { 1 } else { -1 };
    }
}
fn triggers(p: &[i8], n: &[i8]) -> Vec<TileTriggerType> {
    lit_trigger_types(p, n, |spin| spin == 1)
}

#[cfg(test)]
mod tests;
