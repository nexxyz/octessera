//! What inputs changed on a direct layer that no live key covered (a press with Note Preview off,
//! a tile a press darkened, other tiles a press changed, a behavior action) plays at its next
//! step: it plays each changed tile's change since before the input, so a tile that ends where
//! it started plays no On or Off, and a press that turns off a sounding tile still ends its note.

use crate::interpretation::{
    GridSnapshot, InterpretationProfile, TileTriggerIntent, TileTriggerKind,
};
use crate::interpretation_scan::compute_degree;

/// The grid from before the first input since the last step that the step has still to play
/// (`unplayed`, none when it plays from the grid it holds), after an input led from `before` to
/// `after`. Only what a live key covers counts as played: a key going down on a tile the input
/// lit, or up on one it darkened that no step struck while lit (`struck`, per tile), where
/// nothing was still waiting. A press that darkens a tile its key strikes again still plays its
/// Off at the step. Also returns the Offs still waiting on tiles a key went down on, which the
/// step no longer plays while the tile stays lit.
pub(super) fn remember_unplayed(
    unplayed: Option<GridSnapshot>,
    before: &GridSnapshot,
    after: &GridSnapshot,
    live_tiles: &[TileTriggerIntent],
    struck: &[bool],
) -> (Option<GridSnapshot>, Vec<TileTriggerIntent>) {
    let mut unplayed = unplayed.unwrap_or_else(|| before.clone());
    let mut offs = Vec::new();
    for intent in live_tiles {
        let index = intent.y * after.width + intent.x;
        let down = intent.kind == TileTriggerKind::Activate;
        let (Some(seen), Some(&was), Some(&now)) = (
            unplayed.tiles.get_mut(index),
            before.tiles.get(index),
            after.tiles.get(index),
        ) else {
            continue;
        };
        if was == now || now != down {
            continue;
        }
        if *seen == was {
            if down || struck.get(index) != Some(&true) {
                *seen = now;
            }
        } else if down {
            offs.push(TileTriggerIntent {
                kind: TileTriggerKind::Deactivate,
                ..intent.clone()
            });
        }
    }
    let unplayed = (unplayed.tiles != after.tiles).then_some(unplayed);
    (unplayed, offs)
}

/// The step's `intents`, in their order, then the net change to `next` of each tile a press
/// changed since the last step (`unplayed` before the press, `before` the grid the step started
/// from). On such a tile the net change wins: the step's own event stays only where it plays
/// that change, and a tile that ends where it started plays no On or Off; one lit throughout
/// plays a Stable when the layer plays `stable` tiles, as a tile nobody pressed does. On a
/// behavior that `restrikes` a tile it keeps lit (a Looper's recorded press), the step's own
/// strike of a tile lit throughout plays too, as it does on any other step.
pub(super) fn fold_unplayed_presses(
    unplayed: &GridSnapshot,
    before: &GridSnapshot,
    next: &GridSnapshot,
    profile: &InterpretationProfile,
    stable: bool,
    restrikes: bool,
    intents: Vec<TileTriggerIntent>,
) -> Vec<TileTriggerIntent> {
    let width = next.width.max(1);
    let pressed = |index: usize| unplayed.tiles.get(index) != before.tiles.get(index);
    let net = |index: usize| {
        let was = unplayed.tiles.get(index) == Some(&true);
        match (was, next.tiles.get(index) == Some(&true)) {
            (false, true) => Some(TileTriggerKind::Activate),
            (true, false) => Some(TileTriggerKind::Deactivate),
            (true, true) => Some(TileTriggerKind::Stable),
            (false, false) => None,
        }
    };
    let mut folded = intents
        .into_iter()
        .filter(|intent| {
            let index = intent.y * width + intent.x;
            let kind = net(index);
            !pressed(index)
                || kind == Some(intent.kind)
                || (restrikes
                    && intent.kind == TileTriggerKind::Activate
                    && kind == Some(TileTriggerKind::Stable))
        })
        .collect::<Vec<_>>();
    for index in (0..next.tiles.len()).filter(|index| pressed(*index)) {
        let kind = match net(index) {
            Some(TileTriggerKind::Stable) if !stable => continue,
            Some(kind) => kind,
            None => continue,
        };
        let (x, y) = (index % width, index / width);
        if folded
            .iter()
            .any(|intent| (intent.x, intent.y, intent.kind) == (x, y, kind))
        {
            continue;
        }
        folded.push(TileTriggerIntent {
            x,
            y,
            kind,
            degree: compute_degree(next.width, next.height, x, y, profile),
            intensity: crate::DEFAULT_TILE_INTENSITY,
        });
    }
    folded
}
