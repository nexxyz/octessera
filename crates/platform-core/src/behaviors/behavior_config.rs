use super::{native_impl, NativeBehavior};
use crate::behavior::GridInteraction;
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

impl NativeBehavior {
    /// Saved settings that a behavior action turns but that have no settings row of their own; a
    /// settings change keeps them like the rows.
    pub fn action_setting_keys(self) -> &'static [&'static str] {
        match self {
            NativeBehavior::Ising => &["fieldSign"],
            NativeBehavior::Physarum => &["foodPattern"],
            NativeBehavior::SandRipples => &["windDir"],
            _ => &[],
        }
    }

    /// `value` as the behavior reads back its action-turned setting `key`, which falls back to
    /// the setting's default for a value it cannot read; None for no such key.
    pub fn fit_action_setting(self, key: &str, value: &Value) -> Option<Value> {
        if !self.action_setting_keys().contains(&key) {
            return None;
        }
        let state = self.init(serde_json::json!({ key: value })).ok()?;
        self.serialize(&state).ok()?.get(key).cloned()
    }

    /// How the behavior is usually played; a layer that picks it takes that style's Link setup.
    pub fn play_style(self) -> PlayStyle {
        match self {
            NativeBehavior::Sequencer
            | NativeBehavior::Euclid
            | NativeBehavior::Polyrhythm
            | NativeBehavior::Breaks
            | NativeBehavior::Clave
            | NativeBehavior::Groove
            | NativeBehavior::Contour
            | NativeBehavior::Cadence => PlayStyle::GridSequencer,
            NativeBehavior::Keys | NativeBehavior::Looper | NativeBehavior::None => {
                PlayStyle::ImmediatePlay
            }
            NativeBehavior::Pong | NativeBehavior::Blockout => PlayStyle::Game,
            _ => PlayStyle::Generative,
        }
    }

    /// Whether Link plays Hold events for this behavior's tiles that stay lit through a step.
    /// The play behaviors and the games shape their own events, so they get none.
    pub fn reports_stable_tiles(self) -> bool {
        !matches!(
            self,
            NativeBehavior::None
                | NativeBehavior::Keys
                | NativeBehavior::Looper
                | NativeBehavior::Sequencer
                | NativeBehavior::Pong
                | NativeBehavior::Blockout
        )
    }

    /// Whether every press of a tile is a note of its own, even on a tile already lit, so a press
    /// ends the note its tile still sounds and a step strikes a lit tile again.
    pub const fn strikes_each_press(self) -> bool {
        matches!(self, NativeBehavior::Looper)
    }

    /// Whether presses are recorded as they are played: a run of edits to save together.
    pub const fn records_presses(self) -> bool {
        matches!(self, NativeBehavior::Looper)
    }

    /// Whether it draws random numbers, which Build's Seeded repeats.
    pub fn draws_random_numbers(self) -> bool {
        !matches!(
            self,
            NativeBehavior::None
                | NativeBehavior::Keys
                | NativeBehavior::Looper
                | NativeBehavior::Sequencer
        )
    }

    /// Whether the step it is on at Play sounds at Play, as a loop's or a pattern's downbeat,
    /// instead of one step later.
    pub fn plays_a_downbeat(self) -> bool {
        self == NativeBehavior::Looper || self.is_pattern()
    }

    /// Whether a Rate resync starts it over with the new bar, because it counts its steps through
    /// a cycle. A world that grows from step to step keeps going instead of jumping back.
    pub fn restarts_on_resync(self) -> bool {
        matches!(self, NativeBehavior::Looper | NativeBehavior::Sequencer) || self.is_pattern()
    }

    pub fn grid_interaction(self) -> Option<GridInteraction> {
        match self {
            NativeBehavior::Keys => native_impl::grid_interaction_for_keys(),
            NativeBehavior::Looper => native_impl::grid_interaction_for_looper(),
            _ => None,
        }
    }
}
