use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behavior_random::{dithered_pct, tile_roll_pct};
use crate::behaviors::native_impl::config_items::{action_item, number_item};
use crate::behaviors::native_impl::grid_transitions::level_trigger_types;
use crate::behaviors::native_impl::grid_transitions::{PlayedTiles, TILE_COUNT};
use crate::behaviors::native_impl::state_codec::{array_items, capped_field};
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const BLOBS: usize = 8;
const VISIBLE: u8 = 32;
const ACTIVATE: u8 = 80;
const MAX_POS: i16 = 7 * 16 + 15;
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LavaLampState {
    pub x: Vec<i16>,
    pub y: Vec<i16>,
    pub vx: Vec<i16>,
    pub vy: Vec<i16>,
    pub radius: Vec<u8>,
    #[serde(rename = "activeCount")]
    pub active_count: u8,
    #[serde(rename = "heatTicks", skip_serializing, skip_deserializing)]
    pub heat_ticks: u8,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(skip)]
    pub played: PlayedTiles,
    #[serde(rename = "blobCount")]
    pub blob_count: u8,
    #[serde(rename = "viscosityPct")]
    pub viscosity_pct: u8,
    #[serde(rename = "heatPct")]
    pub heat_pct: u8,
    #[serde(rename = "mergePct")]
    pub merge_pct: u8,
    #[serde(rename = "tickCounter", skip_serializing, skip_deserializing)]
    pub tick_counter: u64,
    #[serde(rename = "lastMergeCount", skip_serializing, skip_deserializing)]
    pub last_merge_count: u8,
    /// The Blob Count set since the last step, which the next step brings the lamp to; saved
    /// only while pending, so a lamp saved while stopped keeps it.
    #[serde(rename = "blobTarget", skip_serializing_if = "Option::is_none")]
    pub blob_target: Option<u8>,
}
impl BehaviorWorld for LavaLampState {
    fn init(config: Value) -> Result<LavaLampState, String> {
        let mut s = from_config(&config);
        let f = field(&s);
        s.trigger_types = triggers(&f, &f, &[]);
        Ok(s)
    }

    fn restore(data: Value) -> Result<LavaLampState, String> {
        LavaLampState::init(data)
    }

    fn save(state: &LavaLampState) -> Result<Value, String> {
        let mut saved = crate::behaviors::native_impl::state_codec::serialize(state)?;
        if let Some(count) = state.blob_target {
            saved["blobCount"] = count.clamp(1, BLOBS as u8).into();
        }
        Ok(saved)
    }

    fn on_input(
        mut s: LavaLampState,
        input: DeviceInput,
        _: &mut BehaviorContext,
    ) -> LavaLampState {
        let prev = field(&s);
        let mut forced = Vec::new();
        match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                let px = (x as i16) * 16 + 8;
                let py = (y as i16) * 16 + 8;
                if s.active_count < s.blob_count {
                    let i = usize::from(s.active_count);
                    s.active_count += 1;
                    s.x[i] = px;
                    s.y[i] = py;
                    s.vx[i] = 0;
                    s.vy[i] = 0;
                    s.radius[i] = 18
                } else {
                    let i = nearest(&s, px, py);
                    s.x[i] = px;
                    s.y[i] = py;
                    s.vx[i] = 0;
                    s.vy[i] = 0
                }
                forced.push(grid_index(x, y))
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "heatLamp" =>
            {
                s.heat_ticks = 1;
                s.trigger_types = triggers(&prev, &prev, &[]);
                return s;
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "resetBlobs" =>
            {
                reset_changed(&mut s, &mut forced)
            }
            _ => return s,
        }
        let next = field(&s);
        s.trigger_types = triggers(&prev, &next, &forced);
        s.played.note_input(&lit(&prev));
        s
    }

    fn on_tick(mut s: LavaLampState, _: &mut BehaviorContext) -> LavaLampState {
        let prev = field(&s);
        if let Some(count) = s.blob_target.take() {
            set_blob_count(&mut s, count);
        }
        let mut forced = Vec::new();
        for i in 0..usize::from(s.active_count) {
            if s.tick_counter.is_multiple_of(2) {
                s.vx[i] += tile_roll_pct(s.tick_counter, i, 41) as i16 % 5 - 2;
                s.vy[i] += tile_roll_pct(s.tick_counter, i, 43) as i16 % 5 - 2;
            }
            let lift =
                dithered_pct(s.heat_pct, 5, s.tick_counter, i, 47) + i16::from(s.heat_ticks) * 2;
            s.vy[i] += convection(s.y[i], s.vy[i], lift);
            s.vx[i] += tile_roll_pct(s.tick_counter, i, 5) as i16 % 3 - 1;
            let damp = 100 - i16::from(s.viscosity_pct / 2);
            s.vx[i] = (s.vx[i] * damp / 100).clamp(-12, 12);
            s.vy[i] = (s.vy[i] * damp / 100).clamp(-12, 12);
            s.x[i] += s.vx[i];
            s.y[i] += s.vy[i];
            reflect(&mut s.x[i], &mut s.vx[i]);
            reflect(&mut s.y[i], &mut s.vy[i]);
        }
        merge(&mut s, &mut forced);
        split(&mut s, &mut forced);
        renew_static_tail(&mut s, &prev, &mut forced);
        s.heat_ticks = s.heat_ticks.saturating_sub(1);
        s.tick_counter = s.tick_counter.wrapping_add(1);
        let next = field(&s);
        s.trigger_types = triggers(&prev, &next, &forced);
        s.played
            .pair(&mut s.trigger_types, &lit(&prev), &lit(&next));
        s
    }

    fn render_model(s: &LavaLampState) -> BehaviorRenderModel {
        let f = field(s);
        BehaviorRenderModel {
            tiles: lit(&f),
            palette: crate::BehaviorRenderPalette {
                active: [255, 120, 80],
                inactive: crate::palette::BLACK,
                stable: [160, 50, 120],
            },
            trigger_types: Some(s.trigger_types.clone()),
            tile_colors: None,
        }
    }

    fn set_setting(s: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_u64().unwrap_or(0) as u8;
        match key {
            "blobCount" => s.blob_target = Some(number),
            "viscosityPct" => s.viscosity_pct = number,
            "heatPct" => s.heat_pct = number,
            "mergePct" => s.merge_pct = number,
            _ => return false,
        }
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("blobCount", "Blob Count", 1, 8, 1),
            number_item("viscosityPct", "Viscosity", 0, 100, 1),
            number_item("heatPct", "Heat", 0, 100, 1),
            number_item("mergePct", "Merge", 0, 100, 1),
            action_item("heatLamp", "Heat Lamp"),
            action_item("resetBlobs", "Reset"),
        ]
    }

    fn reset_transport_phase(state: &mut Self) {
        state.tick_counter = 0;
    }
}
fn from_config(v: &Value) -> LavaLampState {
    let mut s = defaults();
    s.x = norm_pos(array_items(v, "x"), &s.x);
    s.y = norm_pos(array_items(v, "y"), &s.y);
    s.vx = norm_vel(array_items(v, "vx"), &s.vx);
    s.vy = norm_vel(array_items(v, "vy"), &s.vy);
    s.radius = norm_r(array_items(v, "radius"), &s.radius);
    s.blob_count = capped_field(v, "blobCount", 4, 8).max(1);
    s.active_count = capped_field(v, "activeCount", s.blob_count, 8).max(1);
    s.blob_target = v
        .get("blobTarget")
        .and_then(Value::as_u64)
        .map(|count| count.clamp(1, 8) as u8);
    s.viscosity_pct = capped_field(v, "viscosityPct", 30, 100);
    s.heat_pct = capped_field(v, "heatPct", 45, 100);
    s.merge_pct = capped_field(v, "mergePct", 25, 100);
    s
}
/// Brings a running lamp to the Blob Count set while it ran: the newest blobs go, or new ones rise
/// from the heated bottom, spread across it.
fn set_blob_count(s: &mut LavaLampState, count: u8) {
    let count = count.clamp(1, BLOBS as u8);
    for i in usize::from(s.active_count)..usize::from(count) {
        rise_from_bottom(s, i);
    }
    s.active_count = count;
    s.blob_count = count;
}
/// Blob `i` starts rising from the heated bottom, spread across it by its number.
fn rise_from_bottom(s: &mut LavaLampState, i: usize) {
    s.x[i] = ((i * 3 + 1) % GRID_WIDTH) as i16 * 16 + 8;
    s.y[i] = 8;
    s.vx[i] = 0;
    s.vy[i] = 1;
    s.radius[i] = 18;
}
fn lit(field: &[u8]) -> Vec<bool> {
    field.iter().map(|v| *v >= VISIBLE).collect()
}
fn defaults() -> LavaLampState {
    let mut s = LavaLampState {
        x: vec![0; BLOBS],
        y: vec![0; BLOBS],
        vx: vec![0; BLOBS],
        vy: vec![0; BLOBS],
        radius: vec![18; BLOBS],
        active_count: 4,
        heat_ticks: 0,
        trigger_types: vec![TileTriggerType::None; TILE_COUNT],
        played: PlayedTiles::default(),
        blob_count: 4,
        viscosity_pct: 30,
        heat_pct: 45,
        merge_pct: 25,
        tick_counter: 0,
        last_merge_count: 0,
        blob_target: None,
    };
    let mut f = Vec::new();
    reset(&mut s, &mut f);
    s
}

fn norm_pos(v: Option<&[Value]>, d: &[i16]) -> Vec<i16> {
    let mut o = v
        .unwrap_or_default()
        .iter()
        .map(|v| v.as_i64().unwrap_or(0).clamp(0, i64::from(MAX_POS)) as i16)
        .collect::<Vec<_>>();
    if o.is_empty() {
        return d.to_vec();
    }
    o.resize(BLOBS, 0);
    o.truncate(BLOBS);
    o
}
fn norm_vel(v: Option<&[Value]>, d: &[i16]) -> Vec<i16> {
    let mut o = v
        .unwrap_or_default()
        .iter()
        .map(|v| v.as_i64().unwrap_or(0).clamp(-12, 12) as i16)
        .collect::<Vec<_>>();
    if o.is_empty() {
        return d.to_vec();
    }
    o.resize(BLOBS, 0);
    o.truncate(BLOBS);
    o
}
fn norm_r(v: Option<&[Value]>, d: &[u8]) -> Vec<u8> {
    let mut o = v
        .unwrap_or_default()
        .iter()
        .map(|v| v.as_u64().unwrap_or(18).clamp(8, 40) as u8)
        .collect::<Vec<_>>();
    if o.is_empty() {
        return d.to_vec();
    }
    o.resize(BLOBS, 18);
    o.truncate(BLOBS);
    o
}

/// Brings back the four starting blobs, with any more Blob Count asks for rising from the bottom.
fn reset(s: &mut LavaLampState, f: &mut Vec<usize>) {
    let pts = [
        (2, 1, 18, 1, -2),
        (5, 2, 22, -1, -1),
        (3, 5, 16, 1, 1),
        (6, 6, 20, -1, 1),
    ];
    s.active_count = s.blob_count;
    for (i, (x, y, r, vx, vy)) in pts.iter().copied().enumerate() {
        s.x[i] = x * 16 + 8;
        s.y[i] = y * 16 + 8;
        s.radius[i] = r;
        s.vx[i] = vx;
        s.vy[i] = vy;
        f.push(grid_index(x as usize, y as usize))
    }
    for i in pts.len()..BLOBS {
        rise_from_bottom(s, i);
    }
}
fn reset_changed(s: &mut LavaLampState, f: &mut Vec<usize>) {
    let before = field(s);
    reset(s, &mut Vec::new());
    let after = field(s);
    for (x, y) in [(2, 1), (5, 2), (3, 5), (6, 6)] {
        let index = grid_index(x, y);
        if before[index] != after[index] && after[index] >= VISIBLE {
            f.push(index);
        }
    }
}
/// The lamp heats its bottom third and cools its top third: warm blobs rise, cooled blobs sink,
/// and in between a blob keeps drifting the way it was going.
fn convection(y: i16, vy: i16, lift: i16) -> i16 {
    if y < MAX_POS / 3 {
        lift
    } else if y > MAX_POS * 2 / 3 {
        -lift
    } else {
        vy.signum() * lift.min(1)
    }
}
fn reflect(p: &mut i16, v: &mut i16) {
    if *p < 0 {
        *p = 0;
        *v = v.abs()
    } else if *p > MAX_POS {
        *p = MAX_POS;
        *v = -v.abs()
    }
}
fn field(s: &LavaLampState) -> Vec<u8> {
    let mut out = vec![0; TILE_COUNT];
    for cy in 0..GRID_HEIGHT {
        for cx in 0..GRID_WIDTH {
            let mut sum = 0u32;
            let px = cx as i32 * 16 + 8;
            let py = cy as i32 * 16 + 8;
            for i in 0..usize::from(s.active_count) {
                let dx = px - i32::from(s.x[i]);
                let dy = py - i32::from(s.y[i]);
                let r = u32::from(s.radius[i]);
                sum = sum.saturating_add(r * r * 16 / ((dx * dx + dy * dy) as u32 + 16));
            }
            out[grid_index(cx, cy)] = sum.min(255) as u8
        }
    }
    out
}
fn nearest(s: &LavaLampState, px: i16, py: i16) -> usize {
    (0..usize::from(s.active_count))
        .min_by_key(|i| {
            let dx = i32::from(s.x[*i] - px);
            let dy = i32::from(s.y[*i] - py);
            dx * dx + dy * dy
        })
        .unwrap_or(0)
}
fn merge(s: &mut LavaLampState, f: &mut Vec<usize>) {
    s.last_merge_count = 0;
    let n = usize::from(s.active_count);
    for i in 0..n {
        for j in i + 1..n {
            let dx = i32::from(s.x[i] - s.x[j]);
            let dy = i32::from(s.y[i] - s.y[j]);
            let avg = i32::from((s.radius[i] + s.radius[j]) / 2);
            if dx * dx + dy * dy < avg * avg
                && tile_roll_pct(s.tick_counter, i * 8 + j, 17) < u32::from(s.merge_pct)
            {
                s.x[i] = (s.x[i] + s.x[j]) / 2;
                s.y[i] = (s.y[i] + s.y[j]) / 2;
                s.vx[i] = (s.vx[i] + s.vx[j]) / 2;
                s.vy[i] = (s.vy[i] + s.vy[j]) / 2;
                s.radius[i] = (s.radius[i] + s.radius[j] / 2).min(40);
                for k in j..n - 1 {
                    s.x[k] = s.x[k + 1];
                    s.y[k] = s.y[k + 1];
                    s.vx[k] = s.vx[k + 1];
                    s.vy[k] = s.vy[k + 1];
                    s.radius[k] = s.radius[k + 1];
                }
                s.active_count -= 1;
                s.last_merge_count = 1;
                f.push(tile_of(s.x[i], s.y[i]));
                return;
            }
        }
    }
}
fn split(s: &mut LavaLampState, f: &mut Vec<usize>) {
    if s.active_count >= 8 {
        return;
    }
    for i in 0..usize::from(s.active_count) {
        if s.radius[i] >= 32
            && tile_roll_pct(s.tick_counter, i, 29)
                < u32::from(s.heat_pct) + u32::from(s.heat_ticks) * 20
        {
            let j = usize::from(s.active_count);
            s.active_count += 1;
            let r = (u16::from(s.radius[i]) * 70 / 100) as u8;
            s.radius[i] = r;
            s.radius[j] = r;
            s.x[j] = (s.x[i] + 8).min(MAX_POS);
            s.y[j] = s.y[i];
            s.x[i] = (s.x[i] - 8).max(0);
            s.vx[j] = -s.vx[i].abs();
            s.vx[i] = s.vx[i].abs();
            s.vy[j] = s.vy[i];
            f.push(tile_of(s.x[i], s.y[i]));
            f.push(tile_of(s.x[j], s.y[j]));
            return;
        }
    }
}
fn renew_static_tail(s: &mut LavaLampState, prev: &[u8], forced: &mut Vec<usize>) {
    let next = field(s);
    if visible_tiles(prev) != visible_tiles(&next) {
        return;
    }
    let i = (s.tick_counter as usize) % usize::from(s.active_count);
    let old = tile_of(s.x[i], s.y[i]);
    let dx = if tile_roll_pct(s.tick_counter, i, 47) < 50 {
        16
    } else {
        -16
    };
    let dy = if tile_roll_pct(s.tick_counter, i, 53) < 50 {
        16
    } else {
        -16
    };
    s.x[i] = (s.x[i] + dx).clamp(0, MAX_POS);
    s.y[i] = (s.y[i] + dy).clamp(0, MAX_POS);
    s.vx[i] = dx / 4;
    s.vy[i] = dy / 4;
    let new = tile_of(s.x[i], s.y[i]);
    if new != old {
        forced.push(new);
    }
}
fn visible_tiles(values: &[u8]) -> Vec<bool> {
    values.iter().map(|value| *value >= VISIBLE).collect()
}
fn tile_of(x: i16, y: i16) -> usize {
    grid_index((x / 16).clamp(0, 7) as usize, (y / 16).clamp(0, 7) as usize)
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
