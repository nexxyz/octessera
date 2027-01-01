//! What inputs changed on a direct layer that no live key covered (a press with Note Preview off, any
//! press while Tile On plays no note, a tile a press darkened, other tiles a press changed, a behavior
//! action) plays at its next step: it plays each changed tile's change since before the input, so a
//! tile that ends where it started plays no On or Off, and a press that turns off a sounding tile
//! still ends its note.

use crate::behaviors::LitTile;
use crate::grid::GRID_WIDTH;
use crate::interpretation::{TileTriggerIntent, TileTriggerKind};
use crate::layer_tiles::{StepTiles, TileEvent};
use crate::TileTriggerKind::{Activate, Deactivate, Stable};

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

/// What plays of the behavior's `step`, which left the tiles `now`, after inputs changed the tiles
/// from `unplayed`, as they last played: a tile that still waits has one event for its input's
/// change and the step's together. Lit throughout, it has what the behavior says of a lit tile.
pub(super) fn with_unplayed(
    step: StepTiles,
    unplayed: Option<&[bool]>,
    now: &[bool],
) -> Vec<TileEvent> {
    let StepTiles {
        before,
        mut events,
        lit_tile,
    } = step;
    let Some(unplayed) = unplayed else {
        return events;
    };
    let waits = |tile: usize| unplayed[tile] != before[tile];
    let due = |tile: usize, said: Option<TileTriggerKind>| match (unplayed[tile], now[tile]) {
        (false, true) => Some(Activate),
        (true, false) => Some(Deactivate),
        (false, false) => None,
        (true, true) => match lit_tile {
            LitTile::StaysOn => Some(Stable),
            LitTile::Silent => None,
            LitTile::StruckAgain => said.filter(|said| *said == Activate),
        },
    };
    events.retain(|(tile, said)| !waits(*tile) || due(*tile, Some(*said)) == Some(*said));
    for tile in (0..now.len()).filter(|tile| waits(*tile)) {
        if let Some(kind) = due(tile, None).filter(|kind| !events.contains(&(tile, *kind))) {
            events.push((tile, kind));
        }
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One tile, `unplayed` before an input and `before` the step that left it `now`, on which the
    /// behavior says `said`.
    fn plays(
        (unplayed, before, now): (bool, bool, bool),
        said: Option<TileTriggerKind>,
        lit_tile: LitTile,
    ) -> Vec<TileTriggerKind> {
        let step = StepTiles {
            before: vec![before],
            events: said.map(|kind| (0, kind)).into_iter().collect(),
            lit_tile,
        };
        let events = with_unplayed(step, Some(&[unplayed]), &[now]);
        events.into_iter().map(|(_, kind)| kind).collect()
    }

    #[test]
    fn a_tile_an_input_darkened_and_the_step_lights_again_was_lit_throughout() {
        let relit = |lit_tile| plays((true, false, true), Some(Activate), lit_tile);
        assert_eq!(relit(LitTile::StaysOn), [Stable]);
        assert_eq!(relit(LitTile::Silent), []);
        assert_eq!(relit(LitTile::StruckAgain), [Activate]);
    }

    #[test]
    fn a_waiting_tile_has_one_event_for_its_input_and_the_step() {
        let plays = |tiles, said| plays(tiles, said, LitTile::StaysOn);
        assert_eq!(plays((false, true, true), Some(Stable)), [Activate]);
        assert_eq!(plays((false, true, true), Some(Activate)), [Activate]);
        assert_eq!(plays((false, true, false), Some(Deactivate)), []);
        assert_eq!(plays((true, false, false), None), [Deactivate]);
    }

    #[test]
    fn a_tile_that_played_already_has_what_the_behavior_says() {
        let plays = |tiles, said| plays(tiles, said, LitTile::StaysOn);
        assert_eq!(plays((true, true, true), Some(Stable)), [Stable]);
        assert_eq!(plays((true, true, false), Some(Deactivate)), [Deactivate]);
    }
}
