use serde::{Deserialize, Serialize};

use crate::interpretation_scan::{compute_degree, scan_line};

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

/// What a scan step at `tick` plays: each tile under the line against `seen`, the tile states the
/// line held one step before, position by position along the line, so dark to lit is On, lit to lit
/// Hold if `stable` asks for it, and lit to dark Off. `seen` then holds this step's tiles, for the
/// next step to compare with, whichever section or way the line moves next.
pub(crate) fn interpret_scan_step(
    seen: &mut [bool],
    tiles: &[bool],
    (width, height): (usize, usize),
    tick: usize,
    profile: &InterpretationProfile,
    stable: bool,
) -> Vec<TileTriggerIntent> {
    scan_line(width, height, tick, &profile.state.tick)
        .into_iter()
        .zip(seen)
        .filter_map(|(tile, seen)| {
            let lit = tiles.get(tile).copied().unwrap_or(false);
            let kind = match (std::mem::replace(seen, lit), lit) {
                (false, true) => TileTriggerKind::Activate,
                (true, false) => TileTriggerKind::Deactivate,
                (true, true) if stable => TileTriggerKind::Stable,
                _ => return None,
            };
            let (x, y) = (tile % width, tile / width);
            Some(TileTriggerIntent {
                x,
                y,
                kind,
                degree: compute_degree(width, height, x, y, profile),
                intensity: crate::DEFAULT_TILE_INTENSITY,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
