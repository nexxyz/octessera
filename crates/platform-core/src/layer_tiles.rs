//! What a layer's Build gives out for Link to play: the tiles, and what the behavior says of them.
//! Link gets nothing else of the world but the tiles' colors, which it passes on unread.

use crate::behavior::BehaviorRenderModel;
use crate::TileTriggerKind;

/// What the behavior says of a tile, by its index: Tile On, Stays On or Tile Off.
pub(crate) type TileEvent = (usize, TileTriggerKind);

/// The tiles as they stand when the layer plays a step.
pub(crate) struct StandingTiles {
    pub model: BehaviorRenderModel,
    /// The page that plays, of a behavior that has pages.
    pub page: Option<(usize, usize)>,
}

/// The tiles before and after something other than a step changed them.
pub(crate) struct TileChange {
    pub before: BehaviorRenderModel,
    pub after: BehaviorRenderModel,
    /// Whether a press ends the note its tile still sounds, as it is a note of its own.
    pub press_ends_note: bool,
}

/// What an input did to the tiles.
pub(crate) struct InputTiles {
    pub change: TileChange,
    /// The tiles the behavior plays at once, as (x, y, down); see `BehaviorContext::play_tile`.
    pub live: Vec<(usize, usize, bool)>,
    /// The tile pressed or let go, as (x, y, down), when the behavior does not play its presses
    /// itself; none for a press on a page that does not play.
    pub left_unplayed: Option<(usize, usize, bool)>,
}
