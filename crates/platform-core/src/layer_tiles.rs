//! What a layer's Build gives out for Link to play: the tiles, and what the behavior says of them.
//! Link gets nothing else of the world.

use crate::behavior::BehaviorRenderModel;

/// The tiles as they stand when the layer plays a step.
pub(crate) struct StandingTiles {
    pub model: BehaviorRenderModel,
    /// The page that plays, of a behavior that has pages.
    pub page: Option<(usize, usize)>,
    /// See `NativeBehavior::reports_stable_tiles`.
    pub reports_stable: bool,
    /// See `NativeBehavior::strikes_each_press`.
    pub strikes_each_press: bool,
}

/// The tiles before and after something other than a step changed them.
pub(crate) struct TileChange {
    pub before: BehaviorRenderModel,
    pub after: BehaviorRenderModel,
    /// See `NativeBehavior::strikes_each_press`.
    pub strikes_each_press: bool,
}

/// What an input did to the tiles.
pub(crate) struct InputTiles {
    pub change: TileChange,
    /// The tiles the behavior plays at once, as (x, y, down); see `BehaviorContext::play_tile`.
    pub live: Vec<(usize, usize, bool)>,
    /// The tile pressed or let go, where the behavior leaves it to Note Preview to play it at
    /// once: a grid sequencer or generative world, but for a press on a page that does not play.
    pub preview: Option<(usize, usize, bool)>,
}
