//! What a behavior says happened to its tiles at a step: Tile On, Stays On, Tile Off.

use super::LitTile;
use crate::behavior::{BehaviorRenderModel, TileTriggerType};
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::layer_tiles::TileEvent;
use crate::TileTriggerKind::{self, Activate, Deactivate, Stable};

/// The events of a step from the tiles `before` to `now`: what the behavior's trigger types say, or
/// each tile's change where they say nothing, and then `lit_tile` of the tiles lit throughout. For a
/// listener that heard of the tiles last as they were in `heard`, before inputs changed them, a tile
/// changed since then has the one event that leads from there to `now`.
pub(crate) fn step_events(
    before: &[bool],
    now: &BehaviorRenderModel,
    heard: Option<&[bool]>,
    lit_tile: LitTile,
) -> Vec<TileEvent> {
    let heard = heard.unwrap_or(before);
    let said = now.trigger_types.as_deref().filter(|said| {
        said.len() >= now.tiles.len() && said.iter().any(|said| *said != TileTriggerType::None)
    });
    let own = |tile: usize| match said {
        Some(said) => match said[tile] {
            TileTriggerType::Activate => Some(Activate),
            TileTriggerType::Deactivate => Some(Deactivate),
            TileTriggerType::Stable | TileTriggerType::None => None,
        },
        None => change(before[tile], now.tiles[tile]).filter(|kind| *kind != Stable),
    };
    let changed = |tile: usize| heard[tile] != before[tile];
    let since_heard = |tile: usize| change(heard[tile], now.tiles[tile]);
    let tiles = 0..now.tiles.len().min(before.len());
    let mut events = Vec::with_capacity(GRID_WIDTH * GRID_HEIGHT);
    events.extend(tiles.clone().filter_map(|tile| {
        let kind = own(tile)?;
        let struck_again = lit_tile == LitTile::StruckAgain && kind == Activate;
        let plays = !changed(tile)
            || since_heard(tile) == Some(kind)
            || struck_again && since_heard(tile) == Some(Stable);
        plays.then_some((tile, kind))
    }));
    if lit_tile == LitTile::StaysOn {
        let stays = |tile: &usize| before[*tile] && now.tiles[*tile] && !changed(*tile);
        let staying = tiles.clone().filter(stays);
        events.extend(
            staying
                .filter(|tile| own(*tile).is_none())
                .map(|tile| (tile, Stable)),
        );
    }
    events.extend(tiles.filter(|tile| changed(*tile)).filter_map(|tile| {
        let kind = since_heard(tile)?;
        let plays = own(tile) != Some(kind) && (kind != Stable || lit_tile == LitTile::StaysOn);
        plays.then_some((tile, kind))
    }));
    events
}

fn change(was: bool, is: bool) -> Option<TileTriggerKind> {
    match (was, is) {
        (false, true) => Some(Activate),
        (true, false) => Some(Deactivate),
        (true, true) => Some(Stable),
        (false, false) => None,
    }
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
            step_events(&grid(&[0, 1]), &now, None, LitTile::StaysOn),
            [(0, Deactivate), (2, Activate), (1, Stable)]
        );
        assert_eq!(
            step_events(&grid(&[0, 1]), &now, None, LitTile::Silent),
            [(0, Deactivate), (2, Activate)]
        );
    }

    #[test]
    fn a_behavior_can_strike_a_tile_that_stays_lit() {
        let now = model(&[0], &[(0, TileTriggerType::Activate)]);
        assert_eq!(
            step_events(&grid(&[0]), &now, None, LitTile::StaysOn),
            [(0, Activate)]
        );
    }

    #[test]
    fn a_tile_an_input_darkened_and_the_step_lights_again_was_lit_throughout() {
        let now = model(&[0], &[(0, TileTriggerType::Activate)]);
        let events = |lit_tile| step_events(&grid(&[]), &now, Some(&grid(&[0])), lit_tile);
        assert_eq!(events(LitTile::StaysOn), [(0, Stable)]);
        assert_eq!(events(LitTile::Silent), []);
        assert_eq!(events(LitTile::StruckAgain), [(0, Activate)]);
    }
}
