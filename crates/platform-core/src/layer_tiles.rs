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

/// A tile that plays at once, `down`, or goes up again, at its intensity.
pub(crate) struct LiveTile {
    pub x: usize,
    pub y: usize,
    pub down: bool,
    pub intensity: u8,
}

/// What an input did to the tiles.
pub(crate) struct InputTiles {
    pub change: TileChange,
    /// The tiles the behavior plays at once; see `BehaviorContext::play_tile`.
    pub live: Vec<LiveTile>,
    /// The tile a press strikes that Note Preview may play at once, or that is let go again; see
    /// `BehaviorWorld::previews_presses`. None for a press on a page that does not play.
    pub previewed: Option<LiveTile>,
    /// The tiles whose last note the input ends; see `BehaviorContext::end_tile`.
    pub ended: Vec<LiveTile>,
}
