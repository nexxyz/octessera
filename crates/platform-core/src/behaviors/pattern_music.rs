use crate::behavior::{
    BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput, TileTriggerType,
};
use crate::behaviors::native_impl::config_items::number_item;
use crate::behaviors::native_impl::grid_transitions::trigger_types_from_tiles;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::KeptAtRestart;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod edits;
mod lanes;

pub use edits::PatternEdit;
use edits::{toggle_edit, EditMasks, EditPositions};
#[cfg(test)]
pub(crate) use lanes::groove_hit_column;
use lanes::tile_active;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatternBehaviorState {
    pub kind: String,
    pub tiles: Vec<bool>,
    #[serde(rename = "triggerTypes", skip_serializing, skip_deserializing)]
    pub trigger_types: Vec<TileTriggerType>,
    /// The step it plays next.
    pub phase: u64,
    /// The step the grid shows, which stands still while the pattern does.
    #[serde(skip)]
    pub shown: u64,
    #[serde(rename = "densityPct")]
    pub density_pct: u8,
    #[serde(rename = "variationPct")]
    pub variation_pct: u8,
    #[serde(rename = "cycleLength")]
    pub cycle_length: u8,
    #[serde(rename = "pattern")]
    pub seed: u32,
    /// Hits pressed in or out on top of the drawn pattern, kept until a Cycle change or a new
    /// behavior.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<PatternEdit>,
}

#[derive(Default, Deserialize)]
struct PatternBehaviorConfig {
    tiles: Option<Vec<bool>>,
    phase: Option<u64>,
    #[serde(rename = "densityPct")]
    density_pct: Option<Value>,
    #[serde(rename = "variationPct")]
    variation_pct: Option<Value>,
    #[serde(rename = "cycleLength")]
    cycle_length: Option<Value>,
    #[serde(rename = "pattern")]
    seed: Option<Value>,
    edits: Option<Vec<Value>>,
}

#[derive(Clone, Copy)]
pub struct PatternBehaviorSpec {
    pub id: &'static str,
    pub density_pct: u8,
    pub variation_pct: u8,
    pub cycle_length: u8,
    pub seed: u32,
}

const SPECS: &[PatternBehaviorSpec] = &[
    spec("weave", 42, 66, 16, 17),
    spec("polyrhythm", 34, 72, 15, 23),
    spec("breaks", 31, 85, 16, 29),
    spec("fills", 28, 78, 8, 31),
    spec("clave", 24, 48, 16, 37),
    spec("groove", 40, 58, 16, 41),
    spec("euclid", 32, 52, 13, 43),
    spec("ostinato", 33, 44, 12, 47),
    spec("motif", 30, 60, 10, 53),
    spec("canon", 35, 50, 14, 59),
    spec("chords", 45, 38, 8, 61),
    spec("contour", 32, 68, 16, 67),
    spec("cadence", 29, 42, 16, 71),
    spec("phrase", 38, 64, 24, 73),
];

const fn spec(
    id: &'static str,
    density_pct: u8,
    variation_pct: u8,
    cycle_length: u8,
    seed: u32,
) -> PatternBehaviorSpec {
    PatternBehaviorSpec {
        id,
        density_pct,
        variation_pct,
        cycle_length,
        seed,
    }
}

pub fn pattern_spec(id: &str) -> Option<PatternBehaviorSpec> {
    SPECS.iter().find(|spec| spec.id == id).copied()
}

/// A saved pattern layer restores like a configured one: its saved fields override the seeded defaults.
pub fn pattern_restore(kind: &str, data: Value) -> Result<PatternBehaviorState, String> {
    pattern_init(kind, data)
}

/// Saves the step after the one the grid shows, not one counted on while it stood still: a press on
/// the loaded tiles edits the step they show.
pub fn pattern_save(state: &PatternBehaviorState) -> Result<Value, String> {
    let mut value = crate::behaviors::native_impl::serialize(state)?;
    if (state.phase, state.shown) != (0, 0) {
        value["phase"] = (state.shown + 1).into();
    }
    Ok(value)
}

pub fn pattern_init(kind: &str, config: Value) -> Result<PatternBehaviorState, String> {
    let spec = pattern_spec(kind).ok_or_else(|| format!("unknown pattern {kind}"))?;
    let mut state = seeded(spec);
    let mut restored_tiles = false;
    if !config.is_null() {
        let cfg: PatternBehaviorConfig = serde_json::from_value(config).unwrap_or_default();
        if let Some(tiles) = cfg.tiles {
            state.tiles = tiles;
            restored_tiles = true;
        }
        if let Some(phase) = cfg.phase {
            state.phase = phase;
        }
        state.density_pct = number_field(cfg.density_pct, state.density_pct, 100);
        state.variation_pct = number_field(cfg.variation_pct, state.variation_pct, 100);
        state.cycle_length = number_field(cfg.cycle_length, state.cycle_length, 32);
        state.seed = seed_field(cfg.seed, state.seed);
        state.edits = cfg
            .edits
            .unwrap_or_default()
            .into_iter()
            .filter_map(|edit| serde_json::from_value(edit).ok())
            .collect();
    }
    state.kind = kind.to_string();
    normalize(&mut state);
    state.shown = state.phase.saturating_sub(1);
    if !restored_tiles {
        let next = std::mem::replace(&mut state.phase, state.shown);
        recompute_tiles(&mut state);
        state.phase = next;
    }
    state.trigger_types = if restored_tiles {
        restored_trigger_types(&state.tiles)
    } else {
        trigger_types_from_tiles(&[false; TILE_COUNT], &state.tiles)
    };
    Ok(state)
}

pub fn pattern_on_input(
    mut state: PatternBehaviorState,
    input: DeviceInput,
    _context: &mut BehaviorContext,
) -> PatternBehaviorState {
    let previous = state.tiles.clone();
    if let DeviceInput::GridPress { x, y } = input {
        if x < GRID_WIDTH && y < GRID_HEIGHT {
            toggle_edit(&mut state, x, y);
        }
    }
    state.trigger_types = trigger_types_from_tiles(&previous, &state.tiles);
    state
}

pub fn pattern_on_tick(
    mut state: PatternBehaviorState,
    _context: &mut BehaviorContext,
) -> PatternBehaviorState {
    let previous = state.tiles.clone();
    recompute_tiles(&mut state);
    state.shown = state.phase;
    state.phase = state.phase.wrapping_add(1);
    state.trigger_types = trigger_types_from_tiles(&previous, &state.tiles);
    state
}

pub(crate) fn reset_transport_phase(state: &mut PatternBehaviorState) {
    let previous = state.tiles.clone();
    state.phase = 0;
    state.shown = 0;
    recompute_tiles(state);
    state.trigger_types = trigger_types_from_tiles(&previous, &state.tiles);
}

/// The step the pattern plays next. Its tiles follow the whole count, as they change from one Cycle
/// to the next, so no shorter stretch repeats.
pub(crate) fn step_in_cycle(state: &PatternBehaviorState) -> (usize, usize) {
    (state.phase as usize, usize::MAX)
}

pub(crate) fn stand_at(state: &mut PatternBehaviorState, step: usize) {
    state.phase = step as u64;
}

/// Goes back to the first step of the page it is on.
pub(crate) fn start_count_over(state: &mut PatternBehaviorState) {
    state.phase -= state.phase % u64::from(state.cycle_length);
}

/// Sets a settings row, keeping the pattern's place; the next step draws with it. A new Cycle
/// changes where lane positions repeat, so it clears the pressed edits. Pattern picks the
/// layout, so it starts the pattern over to show the new one at once.
pub(crate) fn set_setting(state: &mut PatternBehaviorState, key: &str, value: &Value) -> bool {
    let number = value.as_u64().unwrap_or(0);
    match key {
        "densityPct" => state.density_pct = number as u8,
        "variationPct" => state.variation_pct = number as u8,
        "cycleLength" => {
            if number != u64::from(state.cycle_length) {
                state.edits.clear();
            }
            state.cycle_length = number as u8;
        }
        _ => return false,
    }
    normalize(state);
    true
}

/// Pressed edits are made by hand, so new settings keep them, but a new Cycle moves where they
/// repeat and clears them.
pub(crate) fn restart_with(state: &PatternBehaviorState, config: Value) -> (KeptAtRestart, Value) {
    let cycle = config.get("cycleLength").and_then(Value::as_u64);
    let same_cycle = cycle.is_none_or(|cycle| cycle == u64::from(state.cycle_length));
    let mut config = match config {
        Value::Object(config) => config,
        _ => serde_json::Map::new(),
    };
    config.insert("phase".into(), state.phase.into());
    let kept = if same_cycle && !state.edits.is_empty() {
        config.insert("edits".into(), serde_json::json!(state.edits));
        KeptAtRestart::Edits
    } else {
        KeptAtRestart::Nothing
    };
    (kept, Value::Object(config))
}

pub fn pattern_render_model(state: &PatternBehaviorState) -> BehaviorRenderModel {
    BehaviorRenderModel {
        tiles: state.tiles.clone(),
        palette: Default::default(),
        trigger_types: Some(state.trigger_types.clone()),
        tile_colors: None,
        tile_intensities: None,
    }
}

pub fn pattern_config_menu() -> Vec<BehaviorConfigItem> {
    vec![
        number_item("densityPct", "Density", 10, 80, 1),
        number_item("variationPct", "Variation", 0, 100, 1),
        number_item("cycleLength", "Cycle", 4, 32, 1),
        number_item("pattern", "Pattern", 1, 9999, 1),
    ]
}

fn seeded(spec: PatternBehaviorSpec) -> PatternBehaviorState {
    let mut state = PatternBehaviorState {
        kind: spec.id.to_string(),
        tiles: vec![false; TILE_COUNT],
        trigger_types: vec![TileTriggerType::None; TILE_COUNT],
        phase: 0,
        shown: 0,
        density_pct: spec.density_pct,
        variation_pct: spec.variation_pct,
        cycle_length: spec.cycle_length,
        seed: spec.seed,
        edits: Vec::new(),
    };
    recompute_tiles(&mut state);
    state.trigger_types = trigger_types_from_tiles(&[false; TILE_COUNT], &state.tiles);
    state
}

fn recompute_tiles(state: &mut PatternBehaviorState) {
    let edits = (!state.edits.is_empty())
        .then(|| (EditPositions::new(state), EditMasks::new(&state.edits)));
    for y in 0..GRID_HEIGHT {
        for x in 0..GRID_WIDTH {
            let edit = edits
                .as_ref()
                .and_then(|(positions, masks)| masks.at(positions.of(x, y)));
            state.tiles[grid_index(x, y)] = edit.unwrap_or_else(|| tile_active(state, x, y));
        }
    }
}

fn normalize(state: &mut PatternBehaviorState) {
    state.tiles.resize(TILE_COUNT, false);
    state
        .trigger_types
        .resize(TILE_COUNT, TileTriggerType::None);
    state.density_pct = state.density_pct.clamp(10, 80);
    state.variation_pct = state.variation_pct.min(100);
    state.cycle_length = state.cycle_length.clamp(4, 32);
    edits::normalize(&mut state.edits);
    state.seed = if state.seed == 0 {
        pattern_spec(&state.kind).map(|spec| spec.seed).unwrap_or(1)
    } else {
        state.seed.clamp(1, 9999)
    };
}

fn number_field(value: Option<Value>, default: u8, max: u8) -> u8 {
    value
        .and_then(|value| value.as_i64())
        .map(|value| value.clamp(0, i64::from(max)) as u8)
        .unwrap_or(default)
}

fn seed_field(value: Option<Value>, default: u32) -> u32 {
    value
        .and_then(|value| value.as_i64())
        .map(|value| value.clamp(1, 9999) as u32)
        .unwrap_or(default)
}

fn restored_trigger_types(tiles: &[bool]) -> Vec<TileTriggerType> {
    tiles
        .iter()
        .map(|tile| {
            if *tile {
                TileTriggerType::Stable
            } else {
                TileTriggerType::None
            }
        })
        .collect()
}
