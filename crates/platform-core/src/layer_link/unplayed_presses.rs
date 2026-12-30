//! What inputs changed on a direct layer that no live key covered (a press with Note Preview off, any
//! press while Tile On plays no note, a tile a press darkened, other tiles a press changed, a behavior
//! action) plays at its next step: it plays each changed tile's change since before the input, so a
//! tile that ends where it started plays no On or Off, and a press that turns off a sounding tile
//! still ends its note.

use crate::grid::GRID_WIDTH;
use crate::interpretation::{TileTriggerIntent, TileTriggerKind};

/// The tiles from before the first input since the last step that the step has still to play
/// (`unplayed`, none when it plays from the tiles it holds), after an input led from `before` to
/// `after`. Only what a live key covers counts as played: a key going down on a tile the input
/// lit, or up on one it darkened that no step struck while lit (`struck`, per tile), where
/// nothing was still waiting. A press that darkens a tile its key strikes again still plays its
/// Off at the step. The Off still waiting on an `ended` tile the input lit again counts as played
/// too and is the second result, whether or not Tile On plays the press.
pub(super) fn remember_unplayed(
    unplayed: Option<Vec<bool>>,
    before: &[bool],
    after: &[bool],
    live_tiles: &[TileTriggerIntent],
    ended: &[TileTriggerIntent],
    struck: &[bool],
) -> (Option<Vec<bool>>, Vec<TileTriggerIntent>) {
    let mut unplayed = unplayed.unwrap_or_else(|| before.to_vec());
    let mut offs = Vec::new();
    for off in ended {
        let index = off.y * GRID_WIDTH + off.x;
        if let (Some(seen @ true), Some(false), Some(true)) =
            (unplayed.get_mut(index), before.get(index), after.get(index))
        {
            *seen = false;
            offs.push(off.clone());
        }
    }
    for intent in live_tiles {
        let index = intent.y * GRID_WIDTH + intent.x;
        let down = intent.kind == TileTriggerKind::Activate;
        let (Some(seen), Some(&was), Some(&now)) =
            (unplayed.get_mut(index), before.get(index), after.get(index))
        else {
            continue;
        };
        if was == now || now != down || *seen != was {
            continue;
        }
        if down || struck.get(index) != Some(&true) {
            *seen = now;
        }
    }
    let unplayed = (unplayed != after).then_some(unplayed);
    (unplayed, offs)
}
