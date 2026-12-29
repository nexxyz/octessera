use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behavior_random::tile_roll_pct;
use crate::behaviors::native_impl::config_items::{action_item, number_item};
use crate::behaviors::native_impl::grid_transitions::level_trigger_types;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::{array_items, capped_field, text_field};
use crate::behaviors::native_impl::tile_strength::lit_levels;
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const VISIBLE: u8 = 16;
const ACTIVATE: u8 = 64;
/// The dune height that plays loudest; most ridges stand below half of it.
const FULL_HEIGHT: u8 = 72;
const RENEW_BELOW: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandRipplesState {
    pub sand: Vec<u8>,
    pub crest: Vec<u8>,
    #[serde(rename = "windDir")]
    pub wind_dir: String,
    #[serde(rename = "gustTicks", skip_serializing, skip_deserializing)]
    pub gust_ticks: u8,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "windStrengthPct")]
    pub wind_strength_pct: u8,
    #[serde(rename = "depositionPct")]
    pub deposition_pct: u8,
    #[serde(rename = "erosionPct")]
    pub erosion_pct: u8,
    #[serde(rename = "tickCounter", skip_serializing, skip_deserializing)]
    pub tick_counter: u64,
}

impl BehaviorWorld for SandRipplesState {
    fn action_setting_keys() -> &'static [&'static str] {
        &["windDir"]
    }

    fn init(config: Value) -> Result<SandRipplesState, String> {
        let mut s = from_config(&config);
        if s.sand.iter().all(|value| *value == 0) && s.crest.iter().all(|value| *value == 0) {
            seed_dunes(&mut s);
        }
        let r = rendered(&s);
        s.trigger_types = triggers(&r, &r, &[]);
        Ok(s)
    }

    fn restore(data: Value) -> Result<SandRipplesState, String> {
        let mut s = from_config(&data);
        let r = rendered(&s);
        s.trigger_types = triggers(&r, &r, &[]);
        Ok(s)
    }

    fn on_input(
        mut s: SandRipplesState,
        input: DeviceInput,
        _: &mut BehaviorContext,
    ) -> SandRipplesState {
        let prev = rendered(&s);
        let mut forced = Vec::new();
        match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let i = grid_index(x, y);
                let old = (s.sand[i], s.crest[i]);
                s.sand[i] = s.sand[i].saturating_add(96);
                s.crest[i] = s.crest[i].saturating_add(64);
                if (s.sand[i], s.crest[i]) != old && rendered_tile(&s, i) >= VISIBLE {
                    forced.push(i)
                }
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "gust" =>
            {
                s.gust_ticks = 1;
                s.trigger_types = triggers(&prev, &prev, &[]);
                return s;
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "shiftWind" =>
            {
                s.wind_dir = match s.wind_dir.as_str() {
                    "east" => "north",
                    "north" => "west",
                    "west" => "south",
                    _ => "east",
                }
                .into();
                s.trigger_types = triggers(&prev, &prev, &[]);
                return s;
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "seedDunes" =>
            {
                forced = seed_dunes(&mut s);
            }
            _ => return s,
        }
        let next = rendered(&s);
        s.trigger_types = triggers(&prev, &next, &forced);
        s
    }

    fn on_tick(mut s: SandRipplesState, _: &mut BehaviorContext) -> SandRipplesState {
        let prev = rendered(&s);
        let ps = s.sand.clone();
        let pc = s.crest.clone();
        let mut ns = ps.clone();
        let mut nc = pc.iter().map(|v| v.saturating_sub(1)).collect::<Vec<_>>();
        let mut forced = Vec::new();
        let wind =
            (u16::from(s.wind_strength_pct) + if s.gust_ticks > 0 { 35 } else { 0 }).min(100) as u8;
        for i in 0..TILE_COUNT {
            if wind == 0 {
                continue;
            }
            if ps[i] <= pc[i] / 2 || tile_roll_pct(s.tick_counter, i, 7) >= u32::from(s.erosion_pct)
            {
                continue;
            }
            let carried = u32::from(ps[i]) * u32::from(wind);
            let rounding = u32::from(tile_roll_pct(s.tick_counter, i, 23) * 4 < carried % 400);
            let amt = (carried / 400 + rounding).min(u32::from(ps[i])) as u8;
            if amt == 0 {
                continue;
            }
            ns[i] = ns[i].saturating_sub(amt);
            let Some(d) = downwind(i, &s.wind_dir) else {
                continue;
            };
            ns[d] = ns[d].saturating_add(amt);
            forced.push(d);
            if tile_roll_pct(s.tick_counter, d, 17) < u32::from(s.deposition_pct) {
                nc[d] = nc[d].max(ps[i])
            }
        }
        if wind > 0 && visible_count(&rendered_values(&ns, &nc)) < RENEW_BELOW {
            renew_one_dune(&mut ns, &mut nc, s.tick_counter, &mut forced);
        }
        s.sand = ns;
        s.crest = nc;
        s.gust_ticks = s.gust_ticks.saturating_sub(1);
        s.tick_counter = s.tick_counter.wrapping_add(1);
        let next = rendered(&s);
        s.trigger_types = triggers(&prev, &next, &forced);
        s
    }

    fn render_model(s: &SandRipplesState) -> BehaviorRenderModel {
        let heights = s
            .sand
            .iter()
            .zip(&s.crest)
            .map(|(sand, crest)| *sand.max(crest));
        let (tiles, intensities) = lit_levels(heights, VISIBLE, FULL_HEIGHT);
        BehaviorRenderModel {
            tiles,
            palette: crate::BehaviorRenderPalette {
                active: [240, 210, 120],
                inactive: crate::palette::BLACK,
                stable: [150, 120, 70],
            },
            trigger_types: Some(s.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: Some(intensities),
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "windStrengthPct" => state.wind_strength_pct = number as u8,
            "depositionPct" => state.deposition_pct = number as u8,
            "erosionPct" => state.erosion_pct = number as u8,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("windStrengthPct", "Wind Strength", 0, 100, 1),
            number_item("depositionPct", "Deposition", 0, 100, 1),
            number_item("erosionPct", "Erosion", 0, 100, 1),
            action_item("gust", "Gust"),
            action_item("shiftWind", "Shift Wind"),
            action_item("seedDunes", "Plant"),
        ]
    }

    fn reset_transport_phase(state: &mut Self) {
        state.tick_counter = 0;
    }
}
fn from_config(v: &Value) -> SandRipplesState {
    SandRipplesState {
        sand: norm(array_items(v, "sand")),
        crest: norm(array_items(v, "crest")),
        wind_dir: wind(text_field(v, "windDir")),
        gust_ticks: 0,
        trigger_types: Vec::new(),
        wind_strength_pct: capped_field(v, "windStrengthPct", 45, 100),
        deposition_pct: capped_field(v, "depositionPct", 35, 100),
        erosion_pct: capped_field(v, "erosionPct", 25, 100),
        tick_counter: 0,
    }
}

fn norm(v: Option<&[Value]>) -> Vec<u8> {
    let mut o = v
        .unwrap_or_default()
        .iter()
        .map(|v| v.as_u64().unwrap_or(0).min(255) as u8)
        .collect::<Vec<_>>();
    o.resize(TILE_COUNT, 0);
    o
}

fn wind(v: Option<&str>) -> String {
    match v {
        Some("west") => "west",
        Some("north") => "north",
        Some("south") => "south",
        _ => "east",
    }
    .into()
}
fn seed_dunes(s: &mut SandRipplesState) -> Vec<usize> {
    let mut forced = Vec::new();
    for (x, y) in [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 4),
        (4, 4),
        (5, 5),
        (6, 6),
        (7, 6),
    ] {
        let i = grid_index(x, y);
        s.sand[i] = s.sand[i].max(120);
        s.crest[i] = s.crest[i].max(96);
        if rendered_tile(s, i) >= VISIBLE {
            forced.push(i)
        }
    }
    forced
}
fn renew_one_dune(sand: &mut [u8], crest: &mut [u8], tick: u64, forced: &mut Vec<usize>) {
    let start = (tick as usize * 5) % TILE_COUNT;
    let index = (0..TILE_COUNT)
        .map(|offset| (start + offset) % TILE_COUNT)
        .find(|index| sand[*index].max(crest[*index]) < VISIBLE)
        .unwrap_or(start);
    sand[index] = sand[index].max(80);
    crest[index] = crest[index].max(72);
    forced.push(index);
}
fn downwind(i: usize, w: &str) -> Option<usize> {
    let x = i % GRID_WIDTH;
    let y = i / GRID_WIDTH;
    let (nx, ny) = match w {
        "west" => (x.checked_sub(1)?, y),
        "north" => (x, y + 1),
        "south" => (x, y.checked_sub(1)?),
        _ => (x + 1, y),
    };
    if nx < GRID_WIDTH && ny < GRID_HEIGHT {
        Some(grid_index(nx, ny))
    } else {
        None
    }
}
fn rendered(s: &SandRipplesState) -> Vec<u8> {
    rendered_values(&s.sand, &s.crest)
}
fn rendered_values(sand: &[u8], crest: &[u8]) -> Vec<u8> {
    (0..TILE_COUNT).map(|i| sand[i].max(crest[i])).collect()
}
fn visible_count(values: &[u8]) -> usize {
    values.iter().filter(|value| **value >= VISIBLE).count()
}
fn rendered_tile(s: &SandRipplesState, i: usize) -> u8 {
    s.sand[i].max(s.crest[i])
}
fn triggers(p: &[u8], n: &[u8], forced: &[usize]) -> Vec<TileTriggerType> {
    let mut t = level_trigger_types(p, n, VISIBLE, ACTIVATE);
    for i in forced {
        if n[*i] >= VISIBLE {
            t[*i] = TileTriggerType::Activate
        }
    }
    t
}

#[cfg(test)]
mod tests;
