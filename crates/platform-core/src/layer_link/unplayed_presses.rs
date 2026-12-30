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
/// Off at the step. Also returns the Offs still waiting on `ended` tiles a key went down on,
/// which the step no longer plays while the tile stays lit.
pub(super) fn remember_unplayed(
    unplayed: Option<Vec<bool>>,
    before: &[bool],
    after: &[bool],
    live_tiles: &[TileTriggerIntent],
    ended: &[(usize, usize)],
    struck: &[bool],
) -> (Option<Vec<bool>>, Vec<TileTriggerIntent>) {
    let mut unplayed = unplayed.unwrap_or_else(|| before.to_vec());
    let mut offs = Vec::new();
    for intent in live_tiles {
        let index = intent.y * GRID_WIDTH + intent.x;
        let down = intent.kind == TileTriggerKind::Activate;
        let (Some(seen), Some(&was), Some(&now)) =
            (unplayed.get_mut(index), before.get(index), after.get(index))
        else {
            continue;
        };
        if was == now || now != down {
            continue;
        }
        if *seen == was {
            if down || struck.get(index) != Some(&true) {
                *seen = now;
            }
        } else if down && ended.contains(&(intent.x, intent.y)) {
            offs.push(TileTriggerIntent {
                kind: TileTriggerKind::Deactivate,
                ..intent.clone()
            });
        }
    }
    let unplayed = (unplayed != after).then_some(unplayed);
    (unplayed, offs)
}
