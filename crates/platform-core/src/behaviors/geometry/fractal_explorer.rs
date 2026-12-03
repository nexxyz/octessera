use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behaviors::native_impl::config_items::{action_item, enum_item, number_item};
use crate::behaviors::native_impl::grid_transitions::activate_tiles;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::restore_trigger_types;
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const SCALE: i32 = 1024;
const MIN_ZOOM: u16 = 4;
const DEEPEST_ZOOM: u16 = 512;
const MODES: &[&str] = &["mandelbrot", "julia"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FractalExplorerState {
    #[serde(rename = "centerX")]
    pub center_x: i32,
    #[serde(rename = "centerY")]
    pub center_y: i32,
    pub zoom: u16,
    #[serde(rename = "driftX")]
    pub drift_x: i16,
    #[serde(rename = "driftY")]
    pub drift_y: i16,
    #[serde(rename = "juliaCx")]
    pub julia_cx: i16,
    #[serde(rename = "juliaCy")]
    pub julia_cy: i16,
    #[serde(rename = "fractalMode", alias = "mode")]
    pub mode: String,
    #[serde(rename = "regionIndex")]
    pub region_index: u8,
    pub classes: Vec<u8>,
    #[serde(rename = "triggerTypes", skip_serializing)]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "zoomRatePct")]
    pub zoom_rate_pct: u8,
    #[serde(rename = "driftPct")]
    pub drift_pct: u8,
    #[serde(rename = "iterationLimit")]
    pub iteration_limit: u8,
    #[serde(rename = "tickCounter", skip_serializing, skip_deserializing)]
    pub tick_counter: u64,
    /// The direction of the last level pan, which the view keeps while it finds detail there.
    #[serde(skip)]
    pub pan: (i32, i32),
}

#[derive(Default, Deserialize)]
struct Config {
    #[serde(rename = "centerX")]
    center_x: Option<Value>,
    #[serde(rename = "centerY")]
    center_y: Option<Value>,
    zoom: Option<Value>,
    #[serde(rename = "driftX")]
    drift_x: Option<Value>,
    #[serde(rename = "driftY")]
    drift_y: Option<Value>,
    #[serde(rename = "juliaCx")]
    julia_cx: Option<Value>,
    #[serde(rename = "juliaCy")]
    julia_cy: Option<Value>,
    mode: Option<String>,
    #[serde(rename = "fractalMode")]
    fractal_mode: Option<String>,
    #[serde(rename = "regionIndex")]
    region_index: Option<Value>,
    classes: Option<Vec<Value>>,
    #[serde(rename = "triggerTypes")]
    trigger_types: Option<Vec<TileTriggerType>>,
    #[serde(rename = "zoomRatePct")]
    zoom_rate_pct: Option<Value>,
    #[serde(rename = "driftPct")]
    drift_pct: Option<Value>,
    #[serde(rename = "iterationLimit")]
    iteration_limit: Option<Value>,
}

impl BehaviorWorld for FractalExplorerState {
    fn init(config: Value) -> Result<FractalExplorerState, String> {
        let mut s = from_config(config);
        sample_classes(&mut s);
        s.trigger_types = triggers(&s.classes, &s.classes, &[]);
        Ok(s)
    }

    fn restore(data: Value) -> Result<FractalExplorerState, String> {
        let mut s = from_config(data);
        s.trigger_types = triggers(&s.classes, &s.classes, &[]);
        Ok(s)
    }

    fn save(state: &FractalExplorerState) -> Result<Value, String> {
        let mut s = state.clone();
        normalize(&mut s);
        serde_json::to_value(s).map_err(|e| e.to_string())
    }

    fn on_input(
        mut s: FractalExplorerState,
        input: DeviceInput,
        _: &mut BehaviorContext,
    ) -> FractalExplorerState {
        normalize(&mut s);
        let prev = s.classes.clone();
        let forced = match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                s.center_x = (s.center_x + ((2 * x as i32 - 7) * SCALE / i32::from(s.zoom)))
                    .clamp(-4096, 4096);
                s.center_y = (s.center_y + ((2 * y as i32 - 7) * SCALE / i32::from(s.zoom)))
                    .clamp(-4096, 4096);
                sample_classes(&mut s);
                vec![grid_index(x, y)]
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "jumpRegion" =>
            {
                jump_region(&mut s);
                recover_region(&mut s);
                vec![]
            }
            DeviceInput::BehaviorAction(BehaviorActionInput { action_type })
                if action_type == "toggleFractalMode" =>
            {
                s.mode = if s.mode == "mandelbrot" {
                    "julia".into()
                } else {
                    "mandelbrot".into()
                };
                recover_region(&mut s);
                vec![]
            }
            _ => return s,
        };
        s.trigger_types = triggers(&prev, &s.classes, &forced);
        s
    }

    fn on_tick(mut s: FractalExplorerState, _: &mut BehaviorContext) -> FractalExplorerState {
        normalize(&mut s);
        let mut prev = s.classes.clone();
        let next_zoom = next_zoom(s.zoom, s.zoom_rate_pct);
        if next_zoom > DEEPEST_ZOOM {
            jump_to_interesting_region(&mut s);
            prev = s.classes.clone();
        } else if next_zoom == s.zoom && s.drift_pct == 0 {
            sample_classes(&mut s);
            if !is_interesting(&s.classes) {
                jump_to_interesting_region(&mut s);
                prev = s.classes.clone();
            }
        } else if let Some(candidate) =
            best_candidate(&s, next_zoom, next_zoom == s.zoom).or_else(|| {
                (next_zoom != s.zoom)
                    .then(|| best_candidate(&s, s.zoom, true))
                    .flatten()
            })
        {
            s.pan = candidate.step;
            s.center_x = candidate.center_x;
            s.center_y = candidate.center_y;
            s.zoom = candidate.zoom;
            s.classes = candidate.classes;
        } else {
            jump_to_interesting_region(&mut s);
            prev = s.classes.clone();
        }
        s.tick_counter = s.tick_counter.wrapping_add(1);
        s.trigger_types = triggers(&prev, &s.classes, &[]);
        s
    }

    fn render_model(s: &FractalExplorerState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: s.classes.iter().map(|c| *c != 0).collect(),
            palette: crate::BehaviorRenderPalette {
                active: [255, 220, 180],
                inactive: crate::palette::BLACK,
                stable: [100, 80, 200],
            },
            trigger_types: Some(s.trigger_types.clone()),
            tile_colors: None,
        }
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            number_item("zoomRatePct", "Zoom Rate", 0, 100, 1),
            number_item("driftPct", "Drift", 0, 100, 1),
            number_item("iterationLimit", "Iteration Limit", 8, 64, 1),
            enum_item("fractalMode", "Fractal", MODES),
            action_item("jumpRegion", "Jump Region"),
            action_item("toggleFractalMode", "Toggle Fractal Mode"),
        ]
    }

    fn reset_transport_phase(state: &mut Self) {
        state.tick_counter = 0;
    }
}

fn from_config(v: Value) -> FractalExplorerState {
    let c: Config = serde_json::from_value(v).unwrap_or_default();
    let mode = c
        .fractal_mode
        .or(c.mode)
        .unwrap_or_else(|| "mandelbrot".into());
    let mut s = FractalExplorerState {
        center_x: vali(c.center_x, -512, -4096, 4096),
        center_y: vali(c.center_y, 0, -4096, 4096),
        zoom: valu(c.zoom, 12, u32::from(MIN_ZOOM), 16384) as u16,
        drift_x: vali(c.drift_x, 3, -64, 64) as i16,
        drift_y: vali(c.drift_y, 2, -64, 64) as i16,
        julia_cx: vali(c.julia_cx, -700, -2048, 2048) as i16,
        julia_cy: vali(c.julia_cy, 270, -2048, 2048) as i16,
        mode: if MODES.contains(&mode.as_str()) {
            mode
        } else {
            "mandelbrot".into()
        },
        region_index: valu(c.region_index, 0, 0, 7) as u8,
        classes: norm_classes(c.classes),
        trigger_types: restore_trigger_types(c.trigger_types),
        zoom_rate_pct: valu(c.zoom_rate_pct, 8, 0, 100) as u8,
        drift_pct: valu(c.drift_pct, 20, 0, 100) as u8,
        iteration_limit: valu(c.iteration_limit, 24, 8, 64) as u8,
        tick_counter: 0,
        pan: (0, 0),
    };
    normalize(&mut s);
    s
}
fn normalize(s: &mut FractalExplorerState) {
    s.center_x = s.center_x.clamp(-4096, 4096);
    s.center_y = s.center_y.clamp(-4096, 4096);
    s.zoom = s.zoom.clamp(MIN_ZOOM, 16384);
    s.drift_x = s.drift_x.clamp(-64, 64);
    s.drift_y = s.drift_y.clamp(-64, 64);
    s.julia_cx = s.julia_cx.clamp(-2048, 2048);
    s.julia_cy = s.julia_cy.clamp(-2048, 2048);
    if !MODES.contains(&s.mode.as_str()) {
        s.mode = "mandelbrot".into()
    }
    s.region_index = s.region_index.min(7);
    s.classes = norm_classes(Some(s.classes.iter().map(|v| Value::from(*v)).collect()));
    s.trigger_types = restore_trigger_types(Some(s.trigger_types.clone()));
    s.zoom_rate_pct = s.zoom_rate_pct.min(100);
    s.drift_pct = s.drift_pct.min(100);
    s.iteration_limit = s.iteration_limit.clamp(8, 64)
}
fn vali(v: Option<Value>, d: i32, min: i32, max: i32) -> i32 {
    v.and_then(|v| v.as_i64())
        .unwrap_or(i64::from(d))
        .clamp(i64::from(min), i64::from(max)) as i32
}
fn valu(v: Option<Value>, d: u32, min: u32, max: u32) -> u32 {
    v.and_then(|v| v.as_u64())
        .unwrap_or(u64::from(d))
        .clamp(u64::from(min), u64::from(max)) as u32
}
fn norm_classes(v: Option<Vec<Value>>) -> Vec<u8> {
    let mut o = v
        .unwrap_or_default()
        .into_iter()
        .map(|v| v.as_u64().unwrap_or(0).min(2) as u8)
        .collect::<Vec<_>>();
    o.resize(TILE_COUNT, 0);
    o
}
fn sample_classes(s: &mut FractalExplorerState) {
    s.classes = sample_view(
        s.center_x,
        s.center_y,
        s.zoom,
        &s.mode,
        s.julia_cx,
        s.julia_cy,
        s.iteration_limit,
    );
}
fn sample_view(
    center_x: i32,
    center_y: i32,
    zoom: u16,
    mode: &str,
    julia_cx: i16,
    julia_cy: i16,
    iteration_limit: u8,
) -> Vec<u8> {
    let mut classes = vec![0; TILE_COUNT];
    for y in 0..GRID_HEIGHT {
        for x in 0..GRID_WIDTH {
            let idx = grid_index(x, y);
            let mx = center_x + ((2 * x as i32 - 7) * SCALE * 3) / (2 * i32::from(zoom));
            let my = center_y + ((2 * y as i32 - 7) * SCALE * 3) / (2 * i32::from(zoom));
            let (mut zx, mut zy, cx, cy) = if mode == "julia" {
                (mx, my, i32::from(julia_cx), i32::from(julia_cy))
            } else {
                (0, 0, mx, my)
            };
            let mut iter = 0;
            while iter < iteration_limit && zx * zx + zy * zy <= 4 * SCALE * SCALE {
                let nx = (zx * zx - zy * zy) / SCALE + cx;
                zy = (2 * zx * zy) / SCALE + cy;
                zx = nx;
                iter += 1;
            }
            classes[idx] = if iter == iteration_limit {
                0
            } else if iter >= iteration_limit / 4
                && iter <= (u16::from(iteration_limit) * 9 / 10) as u8
            {
                1
            } else {
                2
            };
        }
    }
    classes
}
fn next_zoom(zoom: u16, zoom_rate_pct: u8) -> u16 {
    if zoom_rate_pct == 0 {
        return zoom;
    }
    zoom.saturating_add(((u32::from(zoom_rate_pct) * u32::from(zoom) / 1000).max(1)) as u16)
        .clamp(MIN_ZOOM, 16384)
}
#[derive(Clone)]
struct Candidate {
    step: (i32, i32),
    center_x: i32,
    center_y: i32,
    zoom: u16,
    classes: Vec<u8>,
    score: i32,
}
fn best_candidate(s: &FractalExplorerState, zoom: u16, prefer_moving: bool) -> Option<Candidate> {
    let spacing = (SCALE * 3 / i32::from(zoom)).max(1);
    let directions = [
        (0, 0),
        (0, 1),
        (1, 1),
        (1, 0),
        (1, -1),
        (0, -1),
        (-1, -1),
        (-1, 0),
        (-1, 1),
    ];
    directions
        .into_iter()
        .map(|(dx, dy)| {
            let center_x = (s.center_x + dx * spacing).clamp(-4096, 4096);
            let center_y = (s.center_y + dy * spacing).clamp(-4096, 4096);
            let classes = sample_view(
                center_x,
                center_y,
                zoom,
                &s.mode,
                s.julia_cx,
                s.julia_cy,
                s.iteration_limit,
            );
            Candidate {
                step: (dx, dy),
                center_x,
                center_y,
                zoom,
                score: candidate_score(&classes, dx, dy, s),
                classes,
            }
        })
        .filter(|candidate| candidate.score > 0)
        .filter(|candidate| {
            !prefer_moving || candidate.center_x != s.center_x || candidate.center_y != s.center_y
        })
        .max_by_key(|candidate| (prefer_moving && candidate.step == s.pan, candidate.score))
}
fn candidate_score(classes: &[u8], dx: i32, dy: i32, s: &FractalExplorerState) -> i32 {
    let inside = classes.iter().filter(|class| **class == 0).count() as i32;
    let non_inside = TILE_COUNT as i32 - inside;
    let balance = inside.min(non_inside);
    if balance < 4 || non_inside == TILE_COUNT as i32 {
        return 0;
    }
    let detail = classes.iter().filter(|class| **class == 1).count() as i32;
    let transitions = edge_transitions(classes);
    if transitions == 0 {
        return 0;
    }
    let bias = if s.drift_pct == 0 {
        0
    } else {
        (dx * i32::from(s.drift_x).signum() + dy * i32::from(s.drift_y).signum())
            * i32::from(s.drift_pct)
            / 20
    };
    transitions * 8 + balance * 3 + detail * 2 + bias
}
fn is_interesting(classes: &[u8]) -> bool {
    let inside = classes.iter().filter(|class| **class == 0).count() as i32;
    let non_inside = TILE_COUNT as i32 - inside;
    inside.min(non_inside) >= 4 && non_inside != TILE_COUNT as i32 && edge_transitions(classes) > 0
}
fn jump_to_interesting_region(s: &mut FractalExplorerState) -> bool {
    for _ in 0..2 {
        jump_region(s);
        if recover_region(s) {
            return true;
        }
    }
    sample_classes(s);
    false
}
fn recover_region(s: &mut FractalExplorerState) -> bool {
    if let Some(candidate) =
        best_candidate(s, s.zoom, false).or_else(|| best_candidate(s, 12, false))
    {
        s.center_x = candidate.center_x;
        s.center_y = candidate.center_y;
        s.zoom = candidate.zoom;
        s.classes = candidate.classes;
        return true;
    }
    sample_classes(s);
    false
}
fn edge_transitions(classes: &[u8]) -> i32 {
    let mut transitions = 0;
    for y in 0..GRID_HEIGHT {
        for x in 0..GRID_WIDTH {
            let class = classes[grid_index(x, y)] == 0;
            if x + 1 < GRID_WIDTH && class != (classes[grid_index(x + 1, y)] == 0) {
                transitions += 1;
            }
            if y + 1 < GRID_HEIGHT && class != (classes[grid_index(x, y + 1)] == 0) {
                transitions += 1;
            }
        }
    }
    transitions
}
fn jump_region(s: &mut FractalExplorerState) {
    s.region_index = (s.region_index + 1) % 8;
    let r = [
        (-512, 0, 3, 2, -700, 270),
        (256, 256, -2, 3, 285, 10),
        (-1024, 256, 4, -1, -400, 600),
        (0, -512, 1, 4, 355, 355),
        (768, -256, -3, -2, -800, 156),
        (-256, -768, 2, -3, 45, 618),
        (1024, 0, -4, 1, -726, 188),
        (0, 0, 3, 2, -700, 270),
    ][s.region_index as usize];
    s.center_x = r.0;
    s.center_y = r.1;
    s.drift_x = r.2;
    s.drift_y = r.3;
    s.julia_cx = r.4;
    s.julia_cy = r.5;
    s.zoom = 12
}
fn triggers(p: &[u8], n: &[u8], forced: &[usize]) -> Vec<TileTriggerType> {
    let mut t = (0..TILE_COUNT)
        .map(|i| {
            if p[i] == 0 && n[i] != 0 || n[i] > p[i] {
                TileTriggerType::Activate
            } else if p[i] != 0 && n[i] == 0 {
                TileTriggerType::Deactivate
            } else if n[i] != 0 {
                TileTriggerType::Stable
            } else {
                TileTriggerType::None
            }
        })
        .collect::<Vec<_>>();
    activate_tiles(&mut t, forced);
    t
}

#[cfg(test)]
mod tests;
