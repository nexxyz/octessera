use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    TileTriggerType,
};
use crate::behavior_random::rng;
use crate::behaviors::native_impl::config_items::{action_item, enum_item, number_item};
use crate::behaviors::native_impl::grid_transitions::activate_tiles;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::{array_items, field, text_field};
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
    /// The direction of the last level pan, which the view keeps while it finds detail there.
    pub pan: (i32, i32),
}

impl BehaviorWorld for FractalExplorerState {
    fn init(config: Value) -> Result<FractalExplorerState, String> {
        let mut s = from_config(&config);
        if field(&config, "centerX").is_none() {
            set_region(
                &mut s,
                rand::Rng::gen_range(&mut rng(), 0..REGIONS.len() as u8),
            );
        }
        sample_classes(&mut s);
        if field(&config, "centerX").is_none() && !is_interesting(&s.classes) {
            recover_region(&mut s);
        }
        s.trigger_types = triggers(&s.classes, &s.classes, &[]);
        Ok(s)
    }

    fn restore(data: Value) -> Result<FractalExplorerState, String> {
        let mut s = from_config(&data);
        s.trigger_types = triggers(&s.classes, &s.classes, &[]);
        Ok(s)
    }

    fn on_input(
        mut s: FractalExplorerState,
        input: DeviceInput,
        _: &mut BehaviorContext,
    ) -> FractalExplorerState {
        let prev = s.classes.clone();
        let forced = match input {
            DeviceInput::GridPress { x, y } if x < GRID_WIDTH && y < GRID_HEIGHT => {
                s.center_x = (s.center_x + tile_offset(x, s.zoom)).clamp(-4096, 4096);
                s.center_y = (s.center_y + tile_offset(y, s.zoom)).clamp(-4096, 4096);
                sample_classes(&mut s);
                let index = grid_index(x, y);
                if s.classes[index] == 0 {
                    vec![]
                } else {
                    vec![index]
                }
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
        let prev = s.classes.clone();
        let mut jumped = false;
        let next_zoom = next_zoom(s.zoom, s.zoom_rate_pct);
        if next_zoom > DEEPEST_ZOOM {
            jump_to_interesting_region(&mut s);
            jumped = true;
        } else if next_zoom == s.zoom && s.drift_pct == 0 {
            sample_classes(&mut s);
            if !is_interesting(&s.classes) {
                jump_to_interesting_region(&mut s);
                jumped = true;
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
            jumped = true;
        }
        s.trigger_types = triggers(&prev, &s.classes, &[]);
        if jumped {
            for trigger in &mut s.trigger_types {
                if *trigger == TileTriggerType::Activate {
                    *trigger = TileTriggerType::Stable;
                }
            }
        }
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
            tile_intensities: None,
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        let number = value.as_i64().unwrap_or(0);
        match key {
            "zoomRatePct" => state.zoom_rate_pct = number as u8,
            "driftPct" => state.drift_pct = number as u8,
            "iterationLimit" => state.iteration_limit = number as u8,
            "fractalMode" => state.mode = value.as_str().unwrap_or_default().into(),
            _ => return false,
        }
        true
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
}

fn from_config(v: &Value) -> FractalExplorerState {
    let mode = text_field(v, "fractalMode")
        .or(text_field(v, "mode"))
        .filter(|mode| MODES.contains(mode))
        .unwrap_or("mandelbrot");
    FractalExplorerState {
        center_x: vali(field(v, "centerX"), -512, -4096, 4096),
        center_y: vali(field(v, "centerY"), 0, -4096, 4096),
        zoom: valu(field(v, "zoom"), 12, u32::from(MIN_ZOOM), 16384) as u16,
        drift_x: vali(field(v, "driftX"), 3, -64, 64) as i16,
        drift_y: vali(field(v, "driftY"), 2, -64, 64) as i16,
        julia_cx: vali(field(v, "juliaCx"), -700, -2048, 2048) as i16,
        julia_cy: vali(field(v, "juliaCy"), 270, -2048, 2048) as i16,
        mode: mode.into(),
        region_index: valu(field(v, "regionIndex"), 0, 0, 7) as u8,
        classes: norm_classes(array_items(v, "classes").unwrap_or_default()),
        trigger_types: Vec::new(),
        zoom_rate_pct: valu(field(v, "zoomRatePct"), 8, 0, 100) as u8,
        drift_pct: valu(field(v, "driftPct"), 20, 0, 100) as u8,
        iteration_limit: valu(field(v, "iterationLimit"), 24, 8, 64) as u8,
        pan: pan_field(v),
    }
}

fn pan_field(v: &Value) -> (i32, i32) {
    let step = |index| vali(array_items(v, "pan").and_then(|a| a.get(index)), 0, -1, 1);
    (step(0), step(1))
}

fn vali(v: Option<&Value>, d: i32, min: i32, max: i32) -> i32 {
    v.and_then(|v| v.as_i64())
        .unwrap_or(i64::from(d))
        .clamp(i64::from(min), i64::from(max)) as i32
}
fn valu(v: Option<&Value>, d: u32, min: u32, max: u32) -> u32 {
    v.and_then(|v| v.as_u64())
        .unwrap_or(u64::from(d))
        .clamp(u64::from(min), u64::from(max)) as u32
}
fn norm_classes(v: &[Value]) -> Vec<u8> {
    let mut o = v
        .iter()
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
            let mx = center_x + tile_offset(x, zoom);
            let my = center_y + tile_offset(y, zoom);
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
/// How far tile column or row `tile` samples from the view's center at `zoom`.
fn tile_offset(tile: usize, zoom: u16) -> i32 {
    ((2 * tile as i32 - 7) * SCALE * 3) / (2 * i32::from(zoom))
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
/// Center, drift and Julia constant of each spot the view can fly to.
const REGIONS: [(i32, i32, i16, i16, i16, i16); 8] = [
    (-512, 0, 3, 2, -700, 270),
    (256, 256, -2, 3, 285, 10),
    (-1024, 256, 4, -1, -400, 600),
    (0, -512, 1, 4, 355, 355),
    (768, -256, -3, -2, -800, 156),
    (-256, -768, 2, -3, 45, 618),
    (1024, 0, -4, 1, -726, 188),
    (0, 0, 3, 2, -700, 270),
];
/// Flies to a random other spot, drawn from the layer's random stream.
fn jump_region(s: &mut FractalExplorerState) {
    let others = REGIONS.len() as u8 - 1;
    let step = rand::Rng::gen_range(&mut rng(), 1..=others);
    set_region(s, (s.region_index + step) % REGIONS.len() as u8);
}
fn set_region(s: &mut FractalExplorerState, index: u8) {
    s.region_index = index;
    let r = REGIONS[index as usize];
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
