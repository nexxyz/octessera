//! A loop as a config starts it, and saved and read back.

use super::{
    default_intensities, no_tiles, LooperEvent, LooperMode, LooperState, DEFAULT_LENGTH_STEPS,
    MAX_EVENTS_PER_STEP, MAX_LENGTH_STEPS,
};
use crate::behavior::{TileTriggerType, DEFAULT_TILE_INTENSITY};
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::behaviors::native_impl::state_codec::{array_items, field, number_field, text_field};
use serde::{Deserialize, Serialize};
use serde_json::Value;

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

pub(super) fn fresh(config: Value) -> LooperState {
    let config: LooperConfig = serde_json::from_value(config).unwrap_or_default();
    let length_steps = normalize_length(config.length_steps.unwrap_or(DEFAULT_LENGTH_STEPS));
    LooperState {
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
    }
}

pub(super) fn save(state: &LooperState) -> Result<Value, String> {
    serde_json::to_value(LooperSavedState {
        mode: Some(state.mode.as_str().into()),
        length_steps: Some(state.length_steps),
        step_index: None,
        steps: Some(state.steps.clone()),
    })
    .map_err(|error| error.to_string())
}

pub(super) fn restore(data: &Value) -> LooperState {
    let length_steps = number_field(
        data,
        "lengthSteps",
        DEFAULT_LENGTH_STEPS as u64,
        1,
        MAX_LENGTH_STEPS as u64,
    ) as usize;
    let mut steps = array_items(data, "steps").map_or_else(
        || vec![Vec::new(); length_steps],
        |steps| steps.iter().map(saved_step_events).collect(),
    );
    resize_steps(&mut steps, length_steps);
    let step_index = field(data, "stepIndex").and_then(Value::as_u64);
    LooperState {
        tiles: vec![false; TILE_COUNT],
        trigger_types: vec![TileTriggerType::None; TILE_COUNT],
        held_tiles: vec![false; TILE_COUNT],
        playback_tiles: vec![false; TILE_COUNT],
        steps,
        step_index: (step_index.unwrap_or(0) % length_steps as u64) as usize,
        length_steps,
        mode: normalize_mode(text_field(data, "mode")),
        skip_once: Default::default(),
        recorded_presses: no_tiles(),
        recorded_press_steps: [0; TILE_COUNT],
        released_after_press: no_tiles(),
        keyboard_down: [0; TILE_COUNT],
        tile_intensities: default_intensities(),
    }
}

pub(super) fn normalize_mode(mode: Option<&str>) -> LooperMode {
    match mode {
        Some("play") => LooperMode::Play,
        _ => LooperMode::Overdub,
    }
}

pub(super) fn normalize_length(length: usize) -> usize {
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

pub(super) fn resize_steps(steps: &mut Vec<Vec<LooperEvent>>, length_steps: usize) {
    steps.truncate(MAX_LENGTH_STEPS);
    while steps.len() < length_steps {
        steps.push(Vec::new());
    }
    for events in steps {
        events.retain(|event| event.tile < TILE_COUNT);
        events.truncate(MAX_EVENTS_PER_STEP);
    }
}
