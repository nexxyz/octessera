use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behavior_random::tile_hash as hash;
use crate::behaviors::native_impl::config_items::{action_item, enum_item, number_item};
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::restore_trigger_types;
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const EMPTY: u8 = 0;
const MAX_PHASE: u8 = 4;
const SYMMETRIES: &[&str] = &["cross", "diagonal", "snowflake"];
const NEARLY_FULL_EMPTY_TILES: usize = 4;
const THIN_EVERY_TICKS: u64 = 3;
const GROWING_TICKS: u16 = 8;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrystalGrowthState {
    pub cells: Vec<u8>,
    pub ages: Vec<u16>,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "growthChancePct")]
    pub growth_chance_pct: u8,
    #[serde(rename = "seedInterval")]
    pub seed_interval: u8,
    #[serde(rename = "seedStep")]
    pub seed_step: u8,
    #[serde(rename = "cellLife")]
    pub cell_life: u16,
    pub symmetry: String,
    #[serde(rename = "tickCounter", skip_serializing)]
    pub tick_counter: u64,
}

#[derive(Default, Deserialize)]
struct CrystalGrowthConfig {
    cells: Option<Vec<Value>>,
    ages: Option<Vec<Value>>,
    #[serde(rename = "triggerTypes")]
    trigger_types: Option<Vec<TileTriggerType>>,
    #[serde(rename = "growthChancePct")]
    growth_chance_pct: Option<Value>,
    #[serde(rename = "seedInterval")]
    seed_interval: Option<Value>,
    #[serde(rename = "seedStep")]
    seed_step: Option<Value>,
    #[serde(rename = "cellLife")]
    cell_life: Option<Value>,
    symmetry: Option<String>,
    #[serde(rename = "tickCounter")]
    tick_counter: Option<Value>,
}

impl BehaviorWorld for CrystalGrowthState {
    fn init(config: Value) -> Result<CrystalGrowthState, String> {
        let config: CrystalGrowthConfig = serde_json::from_value(config).unwrap_or_default();
        let mut state = CrystalGrowthState {
            cells: normalize_cells(config.cells.unwrap_or_default()),
            ages: normalize_ages(config.ages.unwrap_or_default()),
            trigger_types: restore_trigger_types(config.trigger_types),
            growth_chance_pct: number_u8(config.growth_chance_pct, 45, 100),
            seed_interval: number_u8(config.seed_interval, 16, 64),
            seed_step: number_u8(config.seed_step, 0, 63),
            cell_life: number_u16(config.cell_life, 128, 256),
            symmetry: normalize_symmetry(config.symmetry),
            tick_counter: config.tick_counter.and_then(|v| v.as_u64()).unwrap_or(0),
        };
        normalize_state(&mut state);
        force_reseed_if_empty(&mut state, &[]);
        let empty = [false; TILE_COUNT];
        state.trigger_types = triggers_from_visible(&empty, &visible(&state.cells));
        Ok(state)
    }

    fn on_input(
        mut state: CrystalGrowthState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> CrystalGrowthState {
        normalize_state(&mut state);
        let previous = visible(&state.cells);
        match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                seed_at(&mut state, grid_index(x, y));
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "seedCrystal" =>
            {
                seed_random(&mut state);
            }
            _ => return state,
        }
        state.trigger_types = triggers_from_visible(&previous, &visible(&state.cells));
        state
    }

    fn on_tick(
        mut state: CrystalGrowthState,
        _context: &mut BehaviorContext,
    ) -> CrystalGrowthState {
        normalize_state(&mut state);
        let previous = visible(&state.cells);
        age_and_dissolve(&mut state);
        grow_candidates(&mut state, &previous);
        scheduled_seed(&mut state, &previous);
        force_reseed_if_empty(&mut state, &previous);
        thin_if_nearly_full(&mut state);
        state.tick_counter = state.tick_counter.saturating_add(1);
        state.trigger_types = triggers_from_visible(&previous, &visible(&state.cells));
        state
    }

    fn render_model(state: &CrystalGrowthState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: visible(&state.cells),
            palette: crate::BehaviorRenderPalette {
                active: [220, 255, 255],
                inactive: crate::palette::BLACK,
                stable: [40, 180, 255],
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
        }
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("growthChancePct", "Growth Chance", 0, 100, 1),
            number_item("seedInterval", "Seed Interval", 0, 64, 1),
            number_item("seedStep", "Seed Step", 0, 63, 1),
            number_item("cellLife", "Cell Life", 0, 256, 1),
            enum_item("symmetry", "Symmetry", SYMMETRIES),
            action_item("seedCrystal", "Seed Crystal"),
        ]
    }

    fn restore(data: Value) -> Result<CrystalGrowthState, String> {
        let mut state = CrystalGrowthState::init(data)?;
        state.trigger_types = visible(&state.cells)
            .into_iter()
            .map(|cell| {
                if cell {
                    TileTriggerType::Stable
                } else {
                    TileTriggerType::None
                }
            })
            .collect();
        Ok(state)
    }

    fn save(state: &CrystalGrowthState) -> Result<Value, String> {
        let mut state = state.clone();
        normalize_state(&mut state);
        serde_json::to_value(state).map_err(|error| error.to_string())
    }

    fn reset_transport_phase(state: &mut Self) {
        state.tick_counter = 0;
    }
}

fn normalize_state(state: &mut CrystalGrowthState) {
    state.cells = normalize_cells(state.cells.iter().map(|cell| Value::from(*cell)).collect());
    state.ages = normalize_ages(state.ages.iter().map(|age| Value::from(*age)).collect());
    state.trigger_types = restore_trigger_types(Some(state.trigger_types.clone()));
    state.growth_chance_pct = state.growth_chance_pct.min(100);
    state.seed_interval = state.seed_interval.min(64);
    state.seed_step = state.seed_step.min(63);
    state.cell_life = state.cell_life.min(256);
    state.symmetry = normalize_symmetry(Some(state.symmetry.clone()));
    for index in 0..TILE_COUNT {
        if state.cells[index] == EMPTY {
            state.ages[index] = 0;
        }
    }
}

fn number_u8(value: Option<Value>, default: u8, max: u8) -> u8 {
    value
        .and_then(|v| v.as_u64())
        .map(|v| v.min(max.into()) as u8)
        .unwrap_or(default)
}

fn number_u16(value: Option<Value>, default: u16, max: u16) -> u16 {
    value
        .and_then(|v| v.as_u64())
        .map(|v| v.min(max.into()) as u16)
        .unwrap_or(default)
}

fn normalize_cells(cells: Vec<Value>) -> Vec<u8> {
    let mut cells = cells
        .into_iter()
        .map(|cell| cell.as_u64().unwrap_or(0).min(MAX_PHASE.into()) as u8)
        .collect::<Vec<_>>();
    cells.resize(TILE_COUNT, EMPTY);
    cells
}

fn normalize_ages(ages: Vec<Value>) -> Vec<u16> {
    let mut ages = ages
        .into_iter()
        .map(|age| age.as_u64().unwrap_or(0).min(u16::MAX.into()) as u16)
        .collect::<Vec<_>>();
    ages.resize(TILE_COUNT, 0);
    ages
}

fn normalize_symmetry(symmetry: Option<String>) -> String {
    let symmetry = symmetry.unwrap_or_else(|| "cross".into());
    if SYMMETRIES.contains(&symmetry.as_str()) {
        symmetry
    } else {
        "cross".into()
    }
}

fn visible(cells: &[u8]) -> Vec<bool> {
    cells.iter().map(|cell| *cell != EMPTY).collect()
}

fn triggers_from_visible(previous: &[bool], next: &[bool]) -> Vec<TileTriggerType> {
    (0..TILE_COUNT)
        .map(|index| match (previous[index], next[index]) {
            (false, true) => TileTriggerType::Activate,
            (true, false) => TileTriggerType::Deactivate,
            (true, true) => TileTriggerType::Stable,
            (false, false) => TileTriggerType::None,
        })
        .collect()
}

fn seed_at(state: &mut CrystalGrowthState, index: usize) {
    if state.cells[index] == EMPTY {
        state.cells[index] = 1;
    }
    state.ages[index] = 0;
}

fn seed_random(state: &mut CrystalGrowthState) {
    seed_random_avoiding(state, &[]);
}

fn seed_random_avoiding(state: &mut CrystalGrowthState, avoid: &[bool]) {
    let mut empty = state
        .cells
        .iter()
        .enumerate()
        .filter_map(|(index, cell)| {
            (*cell == EMPTY && !avoid.get(index).copied().unwrap_or(false)).then_some(index)
        })
        .collect::<Vec<_>>();
    if empty.is_empty() {
        empty = state
            .cells
            .iter()
            .enumerate()
            .filter_map(|(index, cell)| (*cell == EMPTY).then_some(index))
            .collect();
    }
    if empty.is_empty() {
        seed_at(state, deterministic_index(state.tick_counter, 0));
    } else {
        let offset = deterministic_index(state.tick_counter, empty.len());
        seed_at(state, empty[offset]);
    }
}

fn force_reseed_if_empty(state: &mut CrystalGrowthState, avoid: &[bool]) {
    if state.cells.iter().all(|cell| *cell == EMPTY) {
        seed_random_avoiding(state, avoid);
    }
}

fn scheduled_seed(state: &mut CrystalGrowthState, previous: &[bool]) {
    if state.seed_interval > 0
        && state.tick_counter % u64::from(state.seed_interval)
            == u64::from(state.seed_step % state.seed_interval)
    {
        let crowded = (0..TILE_COUNT)
            .map(|index| {
                previous[index]
                    || has_neighbor(previous, index % GRID_WIDTH, index / GRID_WIDTH, "cross")
            })
            .collect::<Vec<_>>();
        let open_ground =
            (0..TILE_COUNT).any(|index| state.cells[index] == EMPTY && !crowded[index]);
        seed_random_avoiding(state, if open_ground { &crowded } else { previous });
    }
}

fn age_and_dissolve(state: &mut CrystalGrowthState) {
    if state.cell_life == 0 {
        return;
    }
    for index in 0..TILE_COUNT {
        if state.cells[index] == EMPTY {
            continue;
        }
        state.ages[index] = state.ages[index].saturating_add(1);
        if state.ages[index] >= state.cell_life {
            state.cells[index] = EMPTY;
            state.ages[index] = 0;
        }
    }
}

/// Crystals grow for their first few ticks from the crystals still standing into tiles that were
/// already empty when the tick began, so a crystal that dissolves leaves its hole open until a
/// seed lands nearby. Growth always leaves one tile open.
fn grow_candidates(state: &mut CrystalGrowthState, previous: &[bool]) {
    let surviving = visible(&state.cells);
    let mut empty = surviving.iter().filter(|lit| !**lit).count();
    let growing = (0..TILE_COUNT)
        .map(|index| surviving[index] && state.ages[index] < GROWING_TICKS)
        .collect::<Vec<_>>();
    let settled = (0..TILE_COUNT)
        .map(|index| surviving[index] && !growing[index])
        .collect::<Vec<_>>();
    for y in 0..GRID_HEIGHT {
        for x in 0..GRID_WIDTH {
            let index = grid_index(x, y);
            if previous[index]
                || !has_neighbor(&growing, x, y, &state.symmetry)
                || has_neighbor(&settled, x, y, "cross")
            {
                continue;
            }
            if empty > 1
                && hash(state.tick_counter, index) % 100 < u64::from(state.growth_chance_pct)
            {
                seed_at(state, index);
                state.ages[index] =
                    youngest_parent_age(&growing, &state.ages, x, y, &state.symmetry) + 1;
                empty -= 1;
            }
        }
    }
}

/// A full grid (only a seed or press fills the last tile) breaks off one crystal at once and a
/// nearly full one every few ticks, slowly enough that most crystals live until Cell Life ages
/// them out.
fn thin_if_nearly_full(state: &mut CrystalGrowthState) {
    let lit = (0..TILE_COUNT)
        .filter(|index| state.cells[*index] != EMPTY)
        .collect::<Vec<_>>();
    let full = lit.len() == TILE_COUNT;
    let nearly_full = lit.len() + NEARLY_FULL_EMPTY_TILES > TILE_COUNT;
    if !full && !(nearly_full && state.tick_counter.is_multiple_of(THIN_EVERY_TICKS)) {
        return;
    }
    let index = lit[deterministic_index(state.tick_counter + 11, lit.len())];
    state.cells[index] = EMPTY;
    state.ages[index] = 0;
}

fn deterministic_index(tick: u64, len: usize) -> usize {
    if len == 0 {
        0
    } else {
        (hash(tick, 0) as usize) % len
    }
}

/// A grown tile joins its crystal one tick older than the youngest growing tile it grew from, so
/// a crystal grows only in its first ticks from the seed and dissolves outward from it.
fn youngest_parent_age(growing: &[bool], ages: &[u16], x: usize, y: usize, symmetry: &str) -> u16 {
    (0..TILE_COUNT)
        .filter(|index| {
            growing[*index]
                && has_neighbor_cell(index % GRID_WIDTH, index / GRID_WIDTH, x, y, symmetry)
        })
        .map(|index| ages[index])
        .min()
        .unwrap_or(0)
}

fn has_neighbor(cells: &[bool], x: usize, y: usize, symmetry: &str) -> bool {
    for sy in 0..GRID_HEIGHT {
        for sx in 0..GRID_WIDTH {
            if cells[grid_index(sx, sy)] && has_neighbor_cell(sx, sy, x, y, symmetry) {
                return true;
            }
        }
    }
    false
}

fn has_neighbor_cell(x: usize, y: usize, target_x: usize, target_y: usize, symmetry: &str) -> bool {
    let offsets: &[(isize, isize)] = match symmetry {
        "diagonal" => &[(-1, -1), (1, -1), (-1, 1), (1, 1)],
        "snowflake" if (x + y).is_multiple_of(2) => {
            &[(-1, 0), (1, 0), (0, -1), (0, 1), (-1, 1), (1, -1)]
        }
        "snowflake" => &[(-1, 0), (1, 0), (0, -1), (0, 1), (1, 1), (-1, -1)],
        _ => &[(-1, 0), (1, 0), (0, -1), (0, 1)],
    };
    offsets.iter().any(|(dx, dy)| {
        let Some(nx) = x.checked_add_signed(*dx) else {
            return false;
        };
        let Some(ny) = y.checked_add_signed(*dy) else {
            return false;
        };
        nx == target_x && ny == target_y && nx < GRID_WIDTH && ny < GRID_HEIGHT
    })
}

#[cfg(test)]
mod tests;
