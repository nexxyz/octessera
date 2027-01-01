//! What a layer's Build gives out for Link to play: the tiles, and what the behavior says of them.
//! Link gets nothing else of the world but the tiles' colors, which it passes on unread.

use crate::behavior::BehaviorRenderModel;
use crate::behaviors::LitTile;
use crate::TileTriggerKind;

/// What the behavior says of a tile, by its index: Tile On, Stays On or Tile Off.
pub(crate) type TileEvent = (usize, TileTriggerKind);

/// What the behavior says of one of its steps.
pub(crate) struct StepTiles {
    /// The tiles the step started from, inputs included.
    pub before: Vec<bool>,
    pub events: Vec<TileEvent>,
    /// What it says of a tile lit before and now; see `BehaviorWorld::lit_tile`.
    pub lit_tile: LitTile,
}

/// The tiles before and after something other than a step changed them.
pub(crate) struct TileChange {
    pub before: BehaviorRenderModel,
    pub after: BehaviorRenderModel,
}

/// What an input did to the tiles.
pub(crate) struct InputTiles {
    pub change: TileChange,
    /// The tiles the behavior plays at once, as (x, y, down); see `BehaviorContext::play_tile`.
    pub live: Vec<(usize, usize, bool)>,
    /// The tiles whose last note the input ends, as (x, y); see `BehaviorContext::end_tile`.
    pub ended: Vec<(usize, usize)>,
    /// The tile pressed or let go, as (x, y, down), when the behavior does not play its presses
    /// itself; none for a press on a page that does not play.
    pub left_unplayed: Option<(usize, usize, bool)>,
    /// How hard the press was played, where it says; see `BehaviorContext::press_intensity`.
    pub press_intensity: Option<u8>,
}
