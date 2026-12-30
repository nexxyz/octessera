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

const VISIBLE: u8 = 96;
const ACTIVATE: u8 = 128;
/// The concentration that plays loudest.
const FULL_CONCENTRATION: u8 = 255;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactionDiffusionState {
    pub a: Vec<u8>,
    pub b: Vec<u8>,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(skip)]
    pub played: PlayedTiles,
    #[serde(rename = "feedPct")]
    pub feed_pct: u8,
    #[serde(rename = "killPct")]
    pub kill_pct: u8,
    #[serde(rename = "diffusionPct")]
    pub diffusion_pct: u8,
    #[serde(rename = "reactionPct")]
    pub reaction_pct: u8,
    #[serde(rename = "seedInterval")]
    pub seed_interval: u8,
    #[serde(rename = "spawnStep")]
    pub spawn_step: u8,
    #[serde(rename = "tickCounter", skip_serializing, skip_deserializing)]
    pub tick_counter: u64,
}

impl BehaviorWorld for ReactionDiffusionState {
    fn init(config: Value) -> Result<ReactionDiffusionState, String> {
        let seed_default = config
            .as_object()
            .map(|object| !object.contains_key("a") && !object.contains_key("b"))
            .unwrap_or(true);
        let mut s = from_config(&config);
        if seed_default && s.b.iter().all(|value| *value == 0) {
            seed(&mut s);
        }
        s.trigger_types = triggers(&s.b, &s.b, &[]);
        Ok(s)
    }

    fn restore(data: Value) -> Result<ReactionDiffusionState, String> {
        let mut s = from_config(&data);
        s.trigger_types = triggers(&s.b, &s.b, &[]);
        Ok(s)
    }

    fn on_input(
        mut state: ReactionDiffusionState,
        input: DeviceInput,
        _: &mut BehaviorContext,
    ) -> ReactionDiffusionState {
        let lit_before = lit(&state.b);
        let prev = state.b.clone();
        let forced = match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                splash(&mut state, x, y)
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "seedChemicals" =>
            {
                seed(&mut state)
            }
            _ => return state,
        };
        state.trigger_types = triggers(&prev, &state.b, &forced);
        state.played.note_input(&lit_before);
        state
    }

    fn on_tick(
        mut state: ReactionDiffusionState,
        _: &mut BehaviorContext,
    ) -> ReactionDiffusionState {
        let lit_start = lit(&state.b);
        let pa = state.a.clone();
        let pb = state.b.clone();
        let mut na = pa.clone();
        let mut nb = pb.clone();
        let feed = band(state.feed_pct, 0.02, 0.06, 0.09);
        let kill = band(state.kill_pct, 0.056, 0.068, 0.092);
        let diffusion_a = band(state.diffusion_pct, 0.0, 0.4, 0.8);
        let diffusion_b = diffusion_a / 3.0;
        let reaction_scale = band(state.reaction_pct, 0.7, 1.0, 1.08);
        let mut rng = crate::behavior_random::rng();
        for y in 0..GRID_HEIGHT {
            for x in 0..GRID_WIDTH {
                let i = grid_index(x, y);
                let (avg_a, avg_b) = avg(&pa, &pb, x, y);
                let (a, b) = (f32::from(pa[i]), f32::from(pb[i]));
                let reaction = reaction_scale * a * b * b / (255.0 * 255.0);
                let da = diffusion_a * (avg_a - a) - reaction + feed * (255.0 - a);
                let db = diffusion_b * (avg_b - b) + reaction - (kill + feed) * b;
                na[i] = (a + da + rng.gen::<f32>()).floor().clamp(0.0, 255.0) as u8;
                nb[i] = (b + db + rng.gen::<f32>()).floor().clamp(0.0, 255.0) as u8;
            }
        }
        state.a = na;
        state.b = nb;
        let forced = if interval_due(
            state.tick_counter as usize,
            state.seed_interval.into(),
            state.spawn_step.into(),
        ) {
            seed_dark_tile(&mut state, &lit_start)
        } else {
            vec![]
        };
        state.tick_counter = state.tick_counter.wrapping_add(1);
        state.trigger_types = triggers(&pb, &state.b, &forced);
        let lit_next = lit(&state.b);
        state
            .played
            .pair(&mut state.trigger_types, &lit_start, &lit_next);
        state
    }

    fn settle_inputs(state: &mut ReactionDiffusionState, lit: &[bool], played: bool) {
        state.played.settle_inputs(lit, played);
    }

    fn render_model(state: &ReactionDiffusionState) -> BehaviorRenderModel {
        let (tiles, intensities) = lit_levels(state.b.iter().copied(), VISIBLE, FULL_CONCENTRATION);
        BehaviorRenderModel {
            tiles,
            palette: crate::BehaviorRenderPalette {
                active: [120, 255, 220],
                inactive: crate::palette::BLACK,
                stable: [40, 120, 100],
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: Some(intensities),
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "feedPct" => state.feed_pct = number as u8,
            "killPct" => state.kill_pct = number as u8,
            "diffusionPct" => state.diffusion_pct = number as u8,
            "reactionPct" => state.reaction_pct = number as u8,
            "seedInterval" => state.seed_interval = number as u8,
            "spawnStep" => state.spawn_step = number as u8,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("feedPct", "Feed", 0, 100, 1),
            number_item("killPct", "Kill", 0, 100, 1),
            number_item("diffusionPct", "Diffusion", 0, 100, 1),
            number_item("reactionPct", "Reaction", 0, 100, 1),
            number_item("seedInterval", "Interval", 0, 64, 1),
            spawn_step_item("spawnStep", &[&["seedInterval"]]),
            action_item("seedChemicals", "Plant"),
            clear_grid_item(),
        ]
    }

    fn clear_grid(state: &mut Self) {
        let lit_before = lit(&state.b);
        let previous = state.b.clone();
        state.a.fill(255);
        state.b.fill(0);
        state.trigger_types = triggers(&previous, &state.b, &[]);
        state.played.note_input(&lit_before);
    }

    fn step_in_cycle(state: &Self) -> Option<(usize, usize)> {
        Some((
            state.tick_counter as usize,
            usize::from(state.seed_interval),
        ))
    }

    fn stand_at(state: &mut Self, step: usize) {
        state.tick_counter = step as u64;
    }
}

fn lit(b: &[u8]) -> Vec<bool> {
    b.iter().map(|v| *v >= VISIBLE).collect()
}

fn from_config(v: &Value) -> ReactionDiffusionState {
    ReactionDiffusionState {
        a: norm(array_items(v, "a").unwrap_or_default(), 255),
        b: norm(array_items(v, "b").unwrap_or_default(), 0),
        trigger_types: Vec::new(),
        played: PlayedTiles::default(),
        feed_pct: capped_field(v, "feedPct", 50, 100),
        kill_pct: capped_field(v, "killPct", 25, 100),
        diffusion_pct: capped_field(v, "diffusionPct", 75, 100),
        reaction_pct: capped_field(v, "reactionPct", 50, 100),
        seed_interval: capped_field(v, "seedInterval", 8, 64),
        spawn_step: capped_field(v, "spawnStep", 2, 63),
        tick_counter: 0,
    }
}

/// A knob's 0-100 % spread over the band where the chemicals neither fill nor empty the grid,
/// with 50 % at `middle`.
fn band(pct: u8, low: f32, middle: f32, high: f32) -> f32 {
    match pct <= 50 {
        true => low + (middle - low) * f32::from(pct) / 50.0,
        false => middle + (high - middle) * f32::from(pct - 50) / 50.0,
    }
}
fn norm(v: &[Value], d: u8) -> Vec<u8> {
    let mut o = v
        .iter()
        .map(|v| v.as_u64().unwrap_or(u64::from(d)).min(255) as u8)
        .collect::<Vec<_>>();
    o.resize(TILE_COUNT, d);
    o
}

fn splash(s: &mut ReactionDiffusionState, x: usize, y: usize) -> Vec<usize> {
    let mut f = Vec::new();
    apply(s, grid_index(x, y), 160, 80, &mut f);
    for index in cardinal_tiles(x, y) {
        apply(s, index, 80, 40, &mut f)
    }
    f
}
fn apply(s: &mut ReactionDiffusionState, i: usize, add_b: u8, sub_a: u8, f: &mut Vec<usize>) {
    let old = s.b[i];
    s.b[i] = s.b[i].saturating_add(add_b);
    s.a[i] = s.a[i].saturating_sub(sub_a);
    if s.b[i] > old {
        f.push(i)
    }
}
fn seed(s: &mut ReactionDiffusionState) -> Vec<usize> {
    let mut f = Vec::new();
    for (x, y) in [(2, 2), (3, 3), (4, 4), (5, 5), (2, 5), (5, 2)] {
        f.extend(splash(s, x, y));
    }
    f
}

/// Splashes a random tile that shows no B and showed none when the tick began, so scheduled seeds
/// land on fresh ground and sound; while fewer than an eighth of the tiles stay dark through the
/// tick that splash is skipped.
fn seed_dark_tile(s: &mut ReactionDiffusionState, lit_start: &[bool]) -> Vec<usize> {
    let dark = (0..TILE_COUNT)
        .filter(|i| s.b[*i] < VISIBLE && !lit_start[*i])
        .collect::<Vec<_>>();
    if dark.len() * 8 < TILE_COUNT {
        return vec![];
    }
    let i = dark[crate::behavior_random::rng().gen_range(0..dark.len())];
    splash(s, i % GRID_WIDTH, i / GRID_WIDTH)
}
fn avg(a: &[u8], b: &[u8], x: usize, y: usize) -> (f32, f32) {
    let mut sa = 0;
    let mut sb = 0;
    let mut c = 0;
    for i in cardinal_tiles(x, y) {
        sa += i32::from(a[i]);
        sb += i32::from(b[i]);
        c += 1
    }
    if c == 0 {
        (
            f32::from(a[grid_index(x, y)]),
            f32::from(b[grid_index(x, y)]),
        )
    } else {
        (sa as f32 / c as f32, sb as f32 / c as f32)
    }
}
fn triggers(p: &[u8], n: &[u8], forced: &[usize]) -> Vec<TileTriggerType> {
    let mut t = level_trigger_types(p, n, VISIBLE, ACTIVATE);
    let shown: Vec<usize> = forced
        .iter()
        .copied()
        .filter(|i| n[*i] >= VISIBLE)
        .collect();
    activate_tiles(&mut t, &shown);
    t
}

#[cfg(test)]
mod tests;
