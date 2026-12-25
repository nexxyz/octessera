use crate::behavior::{
    ActionAnswer, BehaviorConfigItem, BehaviorContext, BehaviorRenderModel, DeviceInput,
    GridInteraction, StepPhase, TileTriggerType,
};
use crate::behaviors::native_impl::config_items::{action_item, number_item};
use crate::behaviors::native_impl::grid_transitions::{trigger_types_from_tiles, TILE_COUNT};
use crate::behaviors::native_impl::state_codec::{array_items, field, number_field, text_field};
use crate::behaviors::BehaviorWorld;
use crate::grid::{grid_index, GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::{default_tile_intensity, DEFAULT_TILE_INTENSITY};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(crate) use recording::record_outside_tile;
use recording::{punch, record_event, take_skip_once};

const DEFAULT_LENGTH_STEPS: usize = 16;
const MAX_LENGTH_STEPS: usize = 64;
const MAX_EVENTS_PER_STEP: usize = 128;
const SKIP_ONCE_SLOTS: usize = 16;

/// An event recorded into a step still to come on this pass, which already sounded live.
type SkipOnce = (u8, LooperEvent);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LooperState {
    pub tiles: Vec<bool>,
    #[serde(rename = "triggerTypes")]
    pub trigger_types: Vec<TileTriggerType>,
    #[serde(rename = "heldTiles")]
    pub held_tiles: Vec<bool>,
    #[serde(rename = "playbackTiles")]
    pub playback_tiles: Vec<bool>,
    pub steps: Vec<Vec<LooperEvent>>,
    #[serde(rename = "stepIndex")]
    pub step_index: usize,
    #[serde(rename = "lengthSteps")]
    pub length_steps: usize,
    pub mode: LooperMode,
    #[serde(skip)]
    skip_once: Vec<SkipOnce>,
    /// The tiles whose press was recorded and whose release is still to come.
    #[serde(skip, default = "no_tiles")]
    recorded_presses: Vec<bool>,
    /// The step each recorded press still waiting for its release lies on.
    #[serde(skip, default = "zero_per_tile")]
    recorded_press_steps: [u8; TILE_COUNT],
    /// The tiles a step pressed and then released, which go dark at the next step.
    #[serde(skip, default = "no_tiles")]
    released_after_press: Vec<bool>,
    /// How many keys recorded from outside the grid are still down on each tile.
    #[serde(skip, default = "zero_per_tile")]
    keyboard_down: [u8; TILE_COUNT],
    /// How hard the last press of each tile, live or replayed, played.
    #[serde(skip, default = "default_intensities")]
    tile_intensities: [u8; TILE_COUNT],
}

/// Whether the looper records presses into its loop or only plays it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LooperMode {
    Overdub,
    Play,
}

impl LooperMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Overdub => "overdub",
            Self::Play => "play",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LooperEvent {
    pub tile: usize,
    pub kind: LooperEventKind,
    /// How hard a press played, 0..127; saved only where it is not the default, and read apart
    /// by `saved_event`.
    #[serde(
        skip_deserializing,
        default = "default_tile_intensity",
        skip_serializing_if = "is_default_intensity"
    )]
    pub intensity: u8,
}

fn is_default_intensity(intensity: &u8) -> bool {
    *intensity == DEFAULT_TILE_INTENSITY
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LooperEventKind {
    Press,
    Release,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct LooperConfig {
    mode: Option<String>,
    #[serde(rename = "lengthSteps")]
    length_steps: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct LooperSavedState {
    mode: Option<String>,
    #[serde(rename = "lengthSteps")]
    length_steps: Option<usize>,
    #[serde(rename = "stepIndex", skip_serializing_if = "Option::is_none")]
    step_index: Option<usize>,
    steps: Option<Vec<Vec<LooperEvent>>>,
}

impl BehaviorWorld for LooperState {
    fn init(config: Value) -> Result<LooperState, String> {
        let config: LooperConfig = serde_json::from_value(config).unwrap_or_default();
        let length_steps = normalize_length(config.length_steps.unwrap_or(DEFAULT_LENGTH_STEPS));
        Ok(LooperState {
            tiles: vec![false; TILE_COUNT],
            trigger_types: vec![TileTriggerType::None; TILE_COUNT],
            held_tiles: vec![false; TILE_COUNT],
            playback_tiles: vec![false; TILE_COUNT],
            steps: vec![Vec::new(); length_steps],
            step_index: 0,
            length_steps,
            mode: normalize_mode(config.mode.as_deref()),
            skip_once: Default::default(),
            recorded_presses: no_tiles(),
            recorded_press_steps: [0; TILE_COUNT],
            released_after_press: no_tiles(),
            keyboard_down: [0; TILE_COUNT],
            tile_intensities: default_intensities(),
        })
    }

    /// The Looper plays every press live, its key down until its release, and records it while
    /// overdubbing; the loop plays back at the layer's steps.
    fn on_input(
        state: LooperState,
        input: DeviceInput,
        context: &mut BehaviorContext,
    ) -> LooperState {
        let phase = context.step_phase;
        match input {
            DeviceInput::GridPress { x, y } => {
                context.play_tile(x, y, true);
                apply_grid_input(state, x, y, LooperEventKind::Press, phase)
            }
            DeviceInput::GridRelease { x, y } => {
                context.play_tile(x, y, false);
                apply_grid_input(state, x, y, LooperEventKind::Release, phase)
            }
            DeviceInput::BehaviorAction(action) if action.action_type == "clearLoop" => {
                clear_loop(state)
            }
            DeviceInput::BehaviorAction(action) => {
                let mode = if let Some(mode) = action.action_type.strip_prefix("setMode:") {
                    normalize_mode(Some(mode))
                } else if action.action_type == "toggleMode" {
                    match state.mode {
                        LooperMode::Overdub => LooperMode::Play,
                        LooperMode::Play => LooperMode::Overdub,
                    }
                } else {
                    return state;
                };
                punch(state, mode, phase)
            }
            _ => state,
        }
    }

    fn on_tick(mut state: LooperState, _context: &mut BehaviorContext) -> LooperState {
        let mut playback_tiles = state.playback_tiles.clone();
        // A press the loop never releases within its length, as a shorter Length can leave one,
        // plays for one step rather than on and on.
        for (tile, lit) in playback_tiles.iter_mut().enumerate() {
            if *lit && (!releases_in_loop(&state, tile) || state.released_after_press[tile]) {
                *lit = false;
            }
        }
        let step = state.step_index;
        // A press sounds for its whole step: a release after it on the same step waits for the next.
        let mut pressed = [false; TILE_COUNT];
        state.released_after_press.fill(false);
        for event in state.steps.get(step).into_iter().flatten() {
            if event.tile >= TILE_COUNT {
                continue;
            }
            // A release that already sounded live still ends what the loop lit of its tile as any
            // release does, such as a press it played again while the pad stayed down a pass and more.
            if take_skip_once(&mut state.skip_once, step, event)
                && event.kind == LooperEventKind::Press
            {
                continue;
            }
            if event.kind == LooperEventKind::Press {
                // Presses of one tile on one step strike it once, at the loudest.
                let intensity = &mut state.tile_intensities[event.tile];
                *intensity = if pressed[event.tile] {
                    event.intensity.max(*intensity)
                } else {
                    event.intensity
                };
                playback_tiles[event.tile] = true;
                pressed[event.tile] = true;
                state.released_after_press[event.tile] = false;
            } else if pressed[event.tile] {
                state.released_after_press[event.tile] = true;
            } else {
                playback_tiles[event.tile] = false;
            }
        }
        state.skip_once.retain(|&(marked, _)| {
            usize::from(marked) != step && usize::from(marked) < state.length_steps
        });
        // A key recorded from outside the grid, such as on a MIDI keyboard, stays down as a pad held
        // down does until its release, without striking: it sounded where it was played.
        let down = down_tiles(&state);
        let tiles = combined_tiles(&down, &playback_tiles);
        let mut trigger_types = trigger_types_from_tiles(&state.tiles, &tiles);
        // A press on a tile still lit from the step before strikes it again.
        for (tile, trigger) in trigger_types.iter_mut().enumerate() {
            if pressed[tile] && !down[tile] {
                *trigger = TileTriggerType::Activate;
            }
        }
        LooperState {
            tiles,
            trigger_types,
            playback_tiles,
            step_index: (state.step_index + 1) % state.length_steps.max(1),
            ..state
        }
    }

    fn reset_transport_phase(state: &mut LooperState) {
        let previous = state.tiles.clone();
        state.step_index = 0;
        // A press that sounded live ahead of step 0 is not played again there.
        state.skip_once.retain(|&(marked, _)| marked == 0);
        state.playback_tiles.fill(false);
        state.tiles = down_tiles(state);
        state.trigger_types = trigger_types_from_tiles(&previous, &state.tiles);
    }

    fn forget_presses_ahead(state: &mut LooperState) {
        state.skip_once.clear();
    }

    fn render_model(state: &LooperState) -> BehaviorRenderModel {
        BehaviorRenderModel {
            tiles: state.tiles.clone(),
            palette: crate::BehaviorRenderPalette {
                active: crate::palette::WHITE,
                inactive: crate::palette::BLACK,
                stable: crate::palette::BLUE,
            },
            trigger_types: Some(state.trigger_types.clone()),
            tile_colors: None,
            tile_intensities: (state.tile_intensities != default_intensities())
                .then_some(state.tile_intensities),
        }
    }

    fn set_setting(state: &mut Self, key: &str, value: &Value) -> bool {
        if key != "lengthSteps" {
            return false;
        }
        set_length(state, value.as_u64().unwrap_or(0) as usize);
        true
    }

    fn config_menu() -> Vec<BehaviorConfigItem> {
        vec![
            action_item("toggleMode", "Punch In/Out"),
            number_item("lengthSteps", "Length", 1, MAX_LENGTH_STEPS as i32, 1),
            action_item("clearLoop", "Clear Loop"),
        ]
    }

    fn action_answer(state: &LooperState, action_type: &str) -> Option<ActionAnswer> {
        match action_type {
            "toggleMode" => Some(ActionAnswer {
                toast: match state.mode {
                    LooperMode::Overdub => "Looper: Overdub",
                    LooperMode::Play => "Looper: Play",
                },
                turned: Some(("mode", state.mode.as_str())),
            }),
            "clearLoop" => Some(ActionAnswer {
                toast: "Loop cleared",
                turned: None,
            }),
            _ => None,
        }
    }

    fn save(state: &LooperState) -> Result<Value, String> {
        serde_json::to_value(LooperSavedState {
            mode: Some(state.mode.as_str().into()),
            length_steps: Some(state.length_steps),
            step_index: None,
            steps: Some(state.steps.clone()),
        })
        .map_err(|error| error.to_string())
    }

    fn restore(data: Value) -> Result<LooperState, String> {
        let length_steps = number_field(
            &data,
            "lengthSteps",
            DEFAULT_LENGTH_STEPS as u64,
            1,
            MAX_LENGTH_STEPS as u64,
        ) as usize;
        let mut steps = array_items(&data, "steps").map_or_else(
            || vec![Vec::new(); length_steps],
            |steps| steps.iter().map(saved_step_events).collect(),
        );
        resize_steps(&mut steps, length_steps);
        let step_index = field(&data, "stepIndex").and_then(Value::as_u64);
        Ok(LooperState {
            tiles: vec![false; TILE_COUNT],
            trigger_types: vec![TileTriggerType::None; TILE_COUNT],
            held_tiles: vec![false; TILE_COUNT],
            playback_tiles: vec![false; TILE_COUNT],
            steps,
            step_index: (step_index.unwrap_or(0) % length_steps as u64) as usize,
            length_steps,
            mode: normalize_mode(text_field(&data, "mode")),
            skip_once: Default::default(),
            recorded_presses: no_tiles(),
            recorded_press_steps: [0; TILE_COUNT],
            released_after_press: no_tiles(),
            keyboard_down: [0; TILE_COUNT],
            tile_intensities: default_intensities(),
        })
    }
}

/// Sets the loop window; the steps past it stay recorded, and the playhead wraps into it. A key
/// down whose press a shrink left outside the window records no release, which would end the
/// tile's note inside it early.
pub(crate) fn set_length(state: &mut LooperState, length_steps: usize) {
    state.length_steps = normalize_length(length_steps);
    resize_steps(&mut state.steps, state.length_steps);
    state.step_index %= state.length_steps;
    for (recorded, step) in state
        .recorded_presses
        .iter_mut()
        .zip(state.recorded_press_steps)
    {
        *recorded &= usize::from(step) < state.length_steps;
    }
}

fn zero_per_tile() -> [u8; TILE_COUNT] {
    [0; TILE_COUNT]
}

fn no_tiles() -> Vec<bool> {
    vec![false; TILE_COUNT]
}

fn default_intensities() -> [u8; TILE_COUNT] {
    [DEFAULT_TILE_INTENSITY; TILE_COUNT]
}

pub fn grid_interaction_for_looper() -> Option<GridInteraction> {
    Some(GridInteraction::Momentary)
}

fn apply_grid_input(
    mut state: LooperState,
    x: usize,
    y: usize,
    kind: LooperEventKind,
    phase: StepPhase,
) -> LooperState {
    if x >= GRID_WIDTH || y >= GRID_HEIGHT {
        return state;
    }
    let index = grid_index(x, y);
    state.held_tiles[index] = matches!(kind, LooperEventKind::Press);
    if state.held_tiles[index] {
        state.tile_intensities[index] = DEFAULT_TILE_INTENSITY;
    }
    if state.mode == LooperMode::Overdub {
        let event = LooperEvent {
            tile: index,
            kind,
            intensity: DEFAULT_TILE_INTENSITY,
        };
        record_event(&mut state, event, phase);
    }
    let tiles = combined_tiles(&down_tiles(&state), &state.playback_tiles);
    let trigger_types = trigger_types_from_tiles(&state.tiles, &tiles);
    LooperState {
        tiles,
        trigger_types,
        ..state
    }
}

/// Whether some step within the loop's length leaves `tile` released: a step whose last event
/// for the tile is a press lights it again.
fn releases_in_loop(state: &LooperState, tile: usize) -> bool {
    state.steps.iter().take(state.length_steps).any(|events| {
        events
            .iter()
            .rev()
            .find(|event| event.tile == tile)
            .is_some_and(|event| event.kind == LooperEventKind::Release)
    })
}

fn clear_loop(state: LooperState) -> LooperState {
    let playback_tiles = vec![false; TILE_COUNT];
    let tiles = combined_tiles(&down_tiles(&state), &playback_tiles);
    let trigger_types = trigger_types_from_tiles(&state.tiles, &tiles);
    LooperState {
        tiles,
        trigger_types,
        playback_tiles,
        steps: vec![Vec::new(); state.length_steps],
        skip_once: Default::default(),
        recorded_presses: no_tiles(),
        ..state
    }
}

/// The tiles down: pads held and keys recorded from outside the grid still down.
fn down_tiles(state: &LooperState) -> Vec<bool> {
    (0..TILE_COUNT)
        .map(|tile| state.held_tiles[tile] || state.keyboard_down[tile] > 0)
        .collect()
}

fn combined_tiles(held_tiles: &[bool], playback_tiles: &[bool]) -> Vec<bool> {
    (0..TILE_COUNT)
        .map(|index| held_tiles[index] || playback_tiles[index])
        .collect()
}

fn normalize_mode(mode: Option<&str>) -> LooperMode {
    match mode {
        Some("play") => LooperMode::Play,
        _ => LooperMode::Overdub,
    }
}

fn normalize_length(length: usize) -> usize {
    length.clamp(1, MAX_LENGTH_STEPS)
}

/// A saved step's events; an unreadable event is left out, and a step that is no list is empty.
fn saved_step_events(step: &Value) -> Vec<LooperEvent> {
    step.as_array()
        .map(|events| events.iter().filter_map(saved_event).collect())
        .unwrap_or_default()
}

/// A saved event, its intensity read leniently so an unreadable one drops no press.
fn saved_event(event: &Value) -> Option<LooperEvent> {
    let default = u64::from(DEFAULT_TILE_INTENSITY);
    Some(LooperEvent {
        intensity: number_field(event, "intensity", default, 0, 127) as u8,
        ..LooperEvent::deserialize(event).ok()?
    })
}

fn resize_steps(steps: &mut Vec<Vec<LooperEvent>>, length_steps: usize) {
    steps.truncate(MAX_LENGTH_STEPS);
    while steps.len() < length_steps {
        steps.push(Vec::new());
    }
    for events in steps {
        events.retain(|event| event.tile < TILE_COUNT);
        events.truncate(MAX_EVENTS_PER_STEP);
    }
}

mod recording;

#[cfg(test)]
mod tests;
