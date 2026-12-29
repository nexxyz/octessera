use super::NativeBehavior;
use serde_json::Value;

/// How a behavior is usually played: a grid sequencer is read by a line moving across it, a
/// generative world plays its own changes, and the immediate-play behaviors and games are played
/// by hand.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlayStyle {
    GridSequencer,
    Generative,
    ImmediatePlay,
    Game,
}

impl PlayStyle {
    /// Whether the behavior itself says what a press plays.
    pub fn plays_its_presses(self) -> bool {
        matches!(self, Self::ImmediatePlay | Self::Game)
    }
}

/// What a behavior says at a step of a tile that was lit and still is, or is again.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LitTile {
    /// Stays On.
    StaysOn,
    /// Nothing.
    Silent,
    /// Tile On where it strikes the tile, as every press is a note of its own; so a press also ends
    /// the note its tile still sounds.
    StruckAgain,
}

/// What of a running world the player made by hand and a restart keeps.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum KeptAtRestart {
    Nothing,
    /// The edits pressed onto what the behavior draws.
    Edits,
    /// The whole drawing or recording.
    World,
}

impl NativeBehavior {
    /// `value` as the behavior reads back its action-turned setting `key`, which falls back to
    /// the setting's default for a value it cannot read; None for no such key.
    pub fn fit_action_setting(self, key: &str, value: &Value) -> Option<Value> {
        if !self.action_setting_keys().contains(&key) {
            return None;
        }
        let state = self.init(serde_json::json!({ key: value })).ok()?;
        self.serialize(&state).ok()?.get(key).cloned()
    }
}
