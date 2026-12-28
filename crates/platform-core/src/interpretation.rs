use serde::{Deserialize, Serialize};

use crate::behavior::TileTriggerType;
use crate::interpretation_scan::{compute_degree, scan_line};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GridSnapshot {
    pub width: usize,
    pub height: usize,
    pub tiles: Vec<bool>,
    #[serde(default)]
    pub trigger_types: Option<Vec<TileTriggerType>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TileTriggerKind {
    Activate,
    Deactivate,
    Stable,
}

crate::wire_name_enum! {
    /// The way a scan line runs through its sections. `PingPong` runs each section out and back
    /// before the next one and plays both its ends twice, so it takes two passes a section.
    #[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
    // Loads through rename_all and saves through the names below; wire_name_enum_tables pins that they agree.
    #[serde(rename_all = "snake_case")]
    pub enum ScanDirection {
        #[default]
        Forward => "forward",
        Reverse => "reverse",
        PingPong => "ping_pong",
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum TickStrategy {
    WholeGridTransitions,
    ScanColumnActive {
        #[serde(default)]
        sections: Option<usize>,
        #[serde(default)]
        direction: ScanDirection,
        /// Every section plays with the mapping of the bottom one.
        #[serde(default)]
        repeat_mapping: bool,
    },
    ScanRowActive {
        #[serde(default)]
        sections: Option<usize>,
        #[serde(default)]
        direction: ScanDirection,
        /// Every section plays with the mapping of the leftmost one.
        #[serde(default)]
        repeat_mapping: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum AxisStrategy {
    ScaleStep { step: i32 },
    TimingOnly,
    Ignore,
}

/// Note Preview: whether a tile press or release plays its change at once. A layer's own
/// steps always play, whatever this says.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterpretationEventProfile {
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterpretationStateProfile {
    pub enabled: bool,
    pub tick: TickStrategy,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterpretationProfile {
    pub id: String,
    pub event: InterpretationEventProfile,
    pub state: InterpretationStateProfile,
    pub x: AxisStrategy,
    pub y: AxisStrategy,
}

impl InterpretationProfile {
    /// Whether a scan line, not the grid's own changes, plays this layer.
    pub fn scans(&self) -> bool {
        self.state.enabled && self.state.tick != TickStrategy::WholeGridTransitions
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TileTriggerIntent {
    pub x: usize,
    pub y: usize,
    pub kind: TileTriggerKind,
    pub degree: i32,
    /// How hard the tile plays, 0..127: its behavior's intensity for it when the event was made.
    #[serde(default = "crate::behavior::default_tile_intensity")]
    pub intensity: u8,
}

/// What a direct step plays going from `previous` to `next`: the behavior's own trigger markers
/// where it sets them, else each tile's change, and with `stable` the tiles lit throughout.
pub(crate) fn interpret_grid_step(
    previous: &GridSnapshot,
    next: &GridSnapshot,
    profile: &InterpretationProfile,
    stable: bool,
) -> Vec<TileTriggerIntent> {
    let mut intents = select_event_candidates(previous, next);
    if stable {
        let stable_tiles = select_stable_candidates(previous, next, &intents);
        intents.extend(stable_tiles);
    }
    with_degrees(intents, next, profile)
}

/// What a scan step at `tick` plays: each tile under the line against `seen`, the tile states the
/// line held one step before, position by position.
pub(crate) fn interpret_scan_step(
    seen: &[bool],
    next: &GridSnapshot,
    tick: usize,
    profile: &InterpretationProfile,
    stable: bool,
) -> Vec<TileTriggerIntent> {
    with_degrees(
        scan_candidates(seen, next, tick, profile, stable),
        next,
        profile,
    )
}

fn with_degrees(
    intents: Vec<(usize, usize, TileTriggerKind)>,
    next: &GridSnapshot,
    profile: &InterpretationProfile,
) -> Vec<TileTriggerIntent> {
    intents
        .into_iter()
        .map(|(x, y, kind)| TileTriggerIntent {
            x,
            y,
            kind,
            degree: compute_degree(next.width, next.height, x, y, profile),
            intensity: crate::DEFAULT_TILE_INTENSITY,
        })
        .collect()
}

fn select_event_candidates(
    previous: &GridSnapshot,
    next: &GridSnapshot,
) -> Vec<(usize, usize, TileTriggerKind)> {
    let Some(trigger_types) = &next.trigger_types else {
        return boolean_transition_candidates(previous, next);
    };
    if trigger_types.len() < next.tiles.len() || previous.tiles.len() < next.tiles.len() {
        return boolean_transition_candidates(previous, next);
    }

    let candidates = trigger_types
        .iter()
        .take(next.tiles.len())
        .enumerate()
        .filter_map(|(index, trigger_type)| {
            let kind = match trigger_type {
                TileTriggerType::Activate => TileTriggerKind::Activate,
                TileTriggerType::Deactivate => TileTriggerKind::Deactivate,
                TileTriggerType::Stable | TileTriggerType::None => {
                    return None;
                }
            };
            Some((index % next.width, index / next.width, kind))
        })
        .collect::<Vec<_>>();
    let has_next_explicit_trigger_markers = trigger_types
        .iter()
        .take(next.tiles.len())
        .any(|trigger_type| *trigger_type != TileTriggerType::None);
    if !candidates.is_empty() || has_next_explicit_trigger_markers {
        return candidates;
    }

    boolean_transition_candidates(previous, next)
}

/// A scan plays the tiles under its line like a direct step whose grid before was, position by
/// position along the line, what `seen` held one step before, so dark to lit is On, lit to lit Hold
/// and lit to dark Off.
fn scan_candidates(
    seen: &[bool],
    next: &GridSnapshot,
    tick: usize,
    profile: &InterpretationProfile,
    stable: bool,
) -> Vec<(usize, usize, TileTriggerKind)> {
    let blank = || GridSnapshot {
        width: next.width,
        height: next.height,
        tiles: vec![false; next.tiles.len()],
        trigger_types: None,
    };
    let (mut before, mut after) = (blank(), blank());
    let line = scan_line(next.width, next.height, tick, &profile.state.tick);
    for (position, tile) in line.into_iter().enumerate() {
        if let Some(lit) = next.tiles.get(tile) {
            before.tiles[tile] = seen.get(position).copied().unwrap_or(false);
            after.tiles[tile] = *lit;
        }
    }
    let mut candidates = boolean_transition_candidates(&before, &after);
    if stable {
        let held = select_stable_candidates(&before, &after, &candidates);
        candidates.extend(held);
    }
    candidates.sort_by_key(|&(x, y, _)| y * next.width + x);
    candidates
}

/// A tile lit before and after the step that fired no On or Off event this step.
fn select_stable_candidates(
    previous: &GridSnapshot,
    next: &GridSnapshot,
    events: &[(usize, usize, TileTriggerKind)],
) -> Vec<(usize, usize, TileTriggerKind)> {
    let len = previous.tiles.len().min(next.tiles.len());
    (0..len)
        .filter(|&index| previous.tiles[index] && next.tiles[index])
        .map(|index| (index % next.width, index / next.width))
        .filter(|&(x, y)| !events.iter().any(|event| (event.0, event.1) == (x, y)))
        .map(|(x, y)| (x, y, TileTriggerKind::Stable))
        .collect()
}

fn boolean_transition_candidates(
    previous: &GridSnapshot,
    next: &GridSnapshot,
) -> Vec<(usize, usize, TileTriggerKind)> {
    let len = previous.tiles.len().min(next.tiles.len());
    (0..len)
        .filter(|&index| previous.tiles[index] != next.tiles[index])
        .map(|index| {
            let kind = if next.tiles[index] {
                TileTriggerKind::Activate
            } else {
                TileTriggerKind::Deactivate
            };
            (index % previous.width, index / previous.width, kind)
        })
        .collect()
}

#[cfg(test)]
mod tests;
