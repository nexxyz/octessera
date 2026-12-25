use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behaviors::native_impl::config_items::{action_item, enum_item, number_item};
use crate::behaviors::native_impl::grid_transitions::trigger_types_from_tiles;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::{array_items, capped_field, field, text_field};
use crate::behaviors::native_impl::tile_strength::default_intensities;
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use rand::Rng;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const EMPTY: u8 = 0;
const LEADER: u8 = 1;
const FLASH: u8 = 2;
/// The path a leader already took: lit, and part of the bolt when it connects.
const TRAIL: u8 = 3;
/// What a leader still feeling its way plays at.
const CRAWL: u8 = 72;
/// What the bolt plays at when it connects.
const BOLT: u8 = 120;
const EDGES: &[&str] = &["north", "east", "south", "west"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaderPos {
    pub x: usize,
    pub y: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LightningState {
    pub tiles: Vec<u8>,
    pub ages: Vec<u8>,
    pub leaders: Vec<LeaderPos>,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "branchChancePct")]
    pub branch_chance_pct: u8,
    #[serde(rename = "jitterChancePct")]
    pub jitter_chance_pct: u8,
    #[serde(rename = "decayTicks")]
    pub decay_ticks: u8,
    #[serde(rename = "leaderLimit")]
    pub leader_limit: u8,
    #[serde(rename = "targetEdge")]
    pub target_edge: String,
}

impl BehaviorWorld for LightningState {
    fn init(config: Value) -> Result<LightningState, String> {
        let mut state = LightningState {
            tiles: normalize_tiles(array_items(&config, "tiles").unwrap_or_default()),
            ages: normalize_ages(array_items(&config, "ages").unwrap_or_default()),
            leaders: field(&config, "leaders")
                .and_then(|leaders| Vec::<LeaderPos>::deserialize(leaders).ok())
                .unwrap_or_default(),
            trigger_types: Vec::new(),
            branch_chance_pct: capped_field(&config, "branchChancePct", 25, 100),
            jitter_chance_pct: capped_field(&config, "jitterChancePct", 20, 100),
            decay_ticks: capped_field(&config, "decayTicks", 4, 16).max(1),
            leader_limit: capped_field(&config, "leaderLimit", 3, 8).max(1),
            target_edge: normalize_edge(text_field(&config, "targetEdge")),
        };
        fit_leaders(&mut state);
        if !visible_any(&state.tiles) {
            start_strike(&mut state);
        }
        let empty = [false; TILE_COUNT];
        state.trigger_types = triggers(&empty, &visible(&state.tiles), false);
        Ok(state)
    }

    fn restore(data: Value) -> Result<LightningState, String> {
        let mut state = LightningState::init(data)?;
        state.trigger_types = visible(&state.tiles)
            .into_iter()
            .map(|v| {
                if v {
                    TileTriggerType::Stable
                } else {
                    TileTriggerType::None
                }
            })
            .collect();
        Ok(state)
    }

    fn on_input(
        mut state: LightningState,
        input: DeviceInput,
        _context: &mut BehaviorContext,
    ) -> LightningState {
        let previous = visible(&state.tiles);
        match input {
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "strikeNow" =>
            {
                start_strike(&mut state)
            }
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                clear(&mut state);
                add_leader(&mut state, x, y);
            }
            _ => return state,
        }
        state.trigger_types = triggers(&previous, &visible(&state.tiles), false);
        state
    }

    fn on_tick(mut state: LightningState, _context: &mut BehaviorContext) -> LightningState {
        let previous = visible(&state.tiles);
        let mut flash = false;
        if state.tiles.contains(&FLASH) {
            for i in 0..TILE_COUNT {
                if state.tiles[i] == FLASH {
                    state.ages[i] = state.ages[i].saturating_add(1);
                }
            }
            if state
                .tiles
                .iter()
                .enumerate()
                .any(|(i, c)| *c == FLASH && state.ages[i] >= state.decay_ticks)
            {
                clear(&mut state);
                start_strike(&mut state);
            }
        } else if state.leaders.is_empty() {
            start_strike(&mut state);
        } else {
            let snapshot = state.leaders.clone();
            advance_leaders(&mut state, &snapshot);
            branch_leaders(&mut state, &snapshot);
            if state
                .leaders
                .iter()
                .any(|p| at_target(p.x, p.y, &state.target_edge))
            {
                enter_flash(&mut state);
                flash = true;
            }
        }
        state.trigger_types = triggers(&previous, &visible(&state.tiles), flash);
        state
    }

    fn render_model(state: &LightningState) -> BehaviorRenderModel {
        let mut intensities = default_intensities();
        for (intensity, tile) in intensities.iter_mut().zip(&state.tiles) {
            match *tile {
                FLASH => *intensity = BOLT,
                LEADER | TRAIL => *intensity = CRAWL,
                _ => {}
            }
        }
        BehaviorRenderModel {
            tiles: visible(&state.tiles),
            palette: crate::BehaviorRenderPalette {
                active: [255, 255, 180],
                inactive: crate::palette::BLACK,
                stable: [80, 180, 255],
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: Some(intensities),
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "branchChancePct" => state.branch_chance_pct = number as u8,
            "jitterChancePct" => state.jitter_chance_pct = number as u8,
            "decayTicks" => state.decay_ticks = number as u8,
            "leaderLimit" => state.leader_limit = number as u8,
            "targetEdge" => state.target_edge = value.as_str().unwrap_or_default().into(),
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("branchChancePct", "Branch Chance", 0, 100, 1),
            number_item("jitterChancePct", "Jitter Chance", 0, 100, 1),
            number_item("decayTicks", "Decay Ticks", 1, 16, 1),
            number_item("leaderLimit", "Leader Limit", 1, 8, 1),
            enum_item("targetEdge", "Target Edge", EDGES),
            action_item("strikeNow", "Strike Now"),
        ]
    }
}

/// Fits saved leaders to the grid and the Leader Limit and to the leader tiles: during a flash
/// there are none; otherwise every leader tile has a leader, past the limit it turns to trail.
fn fit_leaders(s: &mut LightningState) {
    s.leaders.retain(|p| p.x < GRID_WIDTH && p.y < GRID_HEIGHT);
    s.leaders.truncate(s.leader_limit as usize);
    if s.tiles.contains(&FLASH) {
        s.leaders.clear();
        for tile in &mut s.tiles {
            if *tile == LEADER {
                *tile = FLASH;
            }
        }
        return;
    }
    let limit = s.leader_limit as usize;
    for index in 0..TILE_COUNT {
        if s.tiles[index] != LEADER {
            continue;
        }
        let x = index % GRID_WIDTH;
        let y = index / GRID_WIDTH;
        if !s
            .leaders
            .iter()
            .any(|leader| leader.x == x && leader.y == y)
        {
            if s.leaders.len() < limit {
                s.leaders.push(LeaderPos { x, y });
            } else {
                s.tiles[index] = TRAIL;
            }
        }
    }
    let leaders = s.leaders.clone();
    s.tiles
        .iter_mut()
        .zip(s.ages.iter_mut())
        .enumerate()
        .for_each(|(index, (tile, age))| {
            if *tile == LEADER
                && !leaders
                    .iter()
                    .any(|leader| grid_index(leader.x, leader.y) == index)
            {
                *tile = TRAIL;
                *age = 0;
            }
        });
    for leader in leaders {
        s.tiles[grid_index(leader.x, leader.y)] = LEADER;
    }
}

fn normalize_tiles(v: &[Value]) -> Vec<u8> {
    let mut out = v
        .iter()
        .map(|v| v.as_u64().unwrap_or(0).min(u64::from(TRAIL)) as u8)
        .collect::<Vec<_>>();
    out.resize(TILE_COUNT, EMPTY);
    out
}
fn normalize_ages(v: &[Value]) -> Vec<u8> {
    let mut out = v
        .iter()
        .map(|v| v.as_u64().unwrap_or(0).min(u8::MAX.into()) as u8)
        .collect::<Vec<_>>();
    out.resize(TILE_COUNT, 0);
    out
}
fn normalize_edge(v: Option<&str>) -> String {
    match v {
        Some(edge) if EDGES.contains(&edge) => edge.into(),
        _ => "south".into(),
    }
}
fn visible(tiles: &[u8]) -> Vec<bool> {
    tiles.iter().map(|c| *c != EMPTY).collect()
}
fn visible_any(tiles: &[u8]) -> bool {
    tiles.iter().any(|c| *c != EMPTY)
}
fn triggers(prev: &[bool], next: &[bool], flash: bool) -> Vec<TileTriggerType> {
    let mut t = trigger_types_from_tiles(prev, next);
    if flash {
        for (trigger, lit) in t.iter_mut().zip(next) {
            if *lit {
                *trigger = TileTriggerType::Activate;
            }
        }
    }
    t
}
fn clear(s: &mut LightningState) {
    s.tiles.fill(EMPTY);
    s.ages.fill(0);
    s.leaders.clear();
}
fn add_leader(s: &mut LightningState, x: usize, y: usize) {
    if s.leaders.len() < s.leader_limit as usize {
        s.leaders.push(LeaderPos { x, y });
    }
    s.tiles[grid_index(x, y)] = LEADER;
}
fn start_strike(s: &mut LightningState) {
    clear(s);
    let mut rng = crate::behavior_random::rng();
    let (x, y) = match s.target_edge.as_str() {
        "north" => (rng.gen_range(0..GRID_WIDTH), 0),
        "east" => (0, rng.gen_range(0..GRID_HEIGHT)),
        "west" => (GRID_WIDTH - 1, rng.gen_range(0..GRID_HEIGHT)),
        _ => (rng.gen_range(0..GRID_WIDTH), GRID_HEIGHT - 1),
    };
    add_leader(s, x, y);
}
fn at_target(x: usize, y: usize, edge: &str) -> bool {
    match edge {
        "north" => y == GRID_HEIGHT - 1,
        "east" => x == GRID_WIDTH - 1,
        "west" => x == 0,
        _ => y == 0,
    }
}
fn step_toward(x: usize, y: usize, edge: &str, jitter: bool) -> (usize, usize) {
    let mut rng = crate::behavior_random::rng();
    let lateral = if jitter {
        rng.gen_range(0..3) as isize - 1
    } else {
        0
    };
    let (dx, dy) = match edge {
        "north" => (lateral, 1),
        "east" => (1, lateral),
        "west" => (-1, lateral),
        _ => (lateral, -1),
    };
    (
        x.saturating_add_signed(dx).min(GRID_WIDTH - 1),
        y.saturating_add_signed(dy).min(GRID_HEIGHT - 1),
    )
}
fn advance_leaders(s: &mut LightningState, snapshot: &[LeaderPos]) {
    s.leaders.clear();
    for p in snapshot {
        s.tiles[grid_index(p.x, p.y)] = TRAIL;
    }
    for p in snapshot.iter().take(s.leader_limit as usize) {
        let jitter = crate::behavior_random::rng().gen_range(0..100) < s.jitter_chance_pct;
        let (x, y) = step_toward(p.x, p.y, &s.target_edge, jitter);
        add_leader(s, x, y);
    }
}
fn branch_leaders(s: &mut LightningState, snapshot: &[LeaderPos]) {
    for p in snapshot {
        if s.leaders.len() >= s.leader_limit as usize {
            break;
        }
        if crate::behavior_random::rng().gen_range(0..100) < s.branch_chance_pct {
            let (x, y) = step_toward(p.x, p.y, &s.target_edge, true);
            add_leader(s, x, y);
        }
    }
}
fn enter_flash(s: &mut LightningState) {
    for i in 0..TILE_COUNT {
        if s.tiles[i] != EMPTY {
            s.tiles[i] = FLASH;
            s.ages[i] = 0;
        }
    }
    s.leaders.clear();
}

#[cfg(test)]
mod tests;
