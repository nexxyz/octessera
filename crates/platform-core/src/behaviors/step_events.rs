//! What a behavior says happened to its tiles at a step: Tile On, Stays On, Tile Off.

use super::LitTile;
use crate::behavior::{BehaviorRenderModel, TileTriggerType};
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::layer_tiles::TileEvent;
use crate::TileTriggerKind::{Activate, Deactivate, Stable};

/// The events of a step from the tiles `before` to `now`: what the behavior's trigger types say, or
/// each tile's change where they say nothing, and then `lit_tile` of the tiles lit throughout.
pub(crate) fn step_events(
    before: &[bool],
    now: &BehaviorRenderModel,
    lit_tile: LitTile,
) -> Vec<TileEvent> {
    let said = now.trigger_types.as_deref().filter(|said| {
        said.len() >= now.tiles.len() && said.iter().any(|said| *said != TileTriggerType::None)
    });
    let own = |tile: usize| match said {
        Some(said) => match said[tile] {
            TileTriggerType::Activate => Some(Activate),
            TileTriggerType::Deactivate => Some(Deactivate),
            TileTriggerType::Stable | TileTriggerType::None => None,
        },
        None => match (before[tile], now.tiles[tile]) {
            (false, true) => Some(Activate),
            (true, false) => Some(Deactivate),
            _ => None,
        },
    };
    let tiles = 0..now.tiles.len().min(before.len());
    let mut events = Vec::with_capacity(GRID_WIDTH * GRID_HEIGHT);
    events.extend(
        tiles
            .clone()
            .filter_map(|tile| own(tile).map(|kind| (tile, kind))),
    );
    if lit_tile == LitTile::StaysOn {
        let stays = |tile: &usize| before[*tile] && now.tiles[*tile] && own(*tile).is_none();
        events.extend(tiles.filter(stays).map(|tile| (tile, Stable)));
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(lit: &[usize]) -> Vec<bool> {
        (0..GRID_WIDTH * GRID_HEIGHT)
            .map(|tile| lit.contains(&tile))
            .collect()
    }

    fn model(lit: &[usize], said: &[(usize, TileTriggerType)]) -> BehaviorRenderModel {
        let mut trigger_types = vec![TileTriggerType::None; GRID_WIDTH * GRID_HEIGHT];
        for (tile, kind) in said {
            trigger_types[*tile] = *kind;
        }
        BehaviorRenderModel {
            tiles: grid(lit),
            palette: Default::default(),
            trigger_types: Some(trigger_types),
            tile_colors: None,
            tile_intensities: None,
        }
    }

    #[test]
    fn a_behavior_that_says_nothing_gets_its_events_from_its_tiles() {
        let now = model(&[1, 2], &[]);
        assert_eq!(
            step_events(&grid(&[0, 1]), &now, LitTile::StaysOn),
            [(0, Deactivate), (2, Activate), (1, Stable)]
        );
        assert_eq!(
            step_events(&grid(&[0, 1]), &now, LitTile::Silent),
            [(0, Deactivate), (2, Activate)]
        );
    }

    #[test]
    fn a_behavior_can_strike_a_tile_that_stays_lit() {
        let now = model(&[0], &[(0, TileTriggerType::Activate)]);
        assert_eq!(
            step_events(&grid(&[0]), &now, LitTile::StaysOn),
            [(0, Activate)]
        );
    }
}
