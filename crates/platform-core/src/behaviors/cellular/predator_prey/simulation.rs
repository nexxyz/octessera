use crate::behavior::TileTriggerType;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;
use crate::grid::{cardinal_tiles, surrounding_tiles, GRID_WIDTH};
use rand::seq::SliceRandom;
use rand::Rng;

use super::{PredatorPreyState, EMPTY, GRASS, HERBIVORE, PREDATOR};

/// What one tick builds: the next tiles and energies, the tiles already claimed or eaten, and
/// the tiles whose triggers it forces.
pub(super) struct StepBuffers<'a> {
    pub(super) next: &'a mut [u8],
    pub(super) energy: &'a mut [u8],
    pub(super) reserved: &'a mut [bool],
    pub(super) eaten: &'a mut [bool],
    pub(super) bursts: &'a mut Vec<usize>,
    pub(super) force_activate: &'a mut Vec<usize>,
}

/// Moves the animal `kind` on tile `i`: onto food beside it, where it eats its fill and may leave
/// young behind, else onto open ground, else it stays; without food it hungers and may starve.
pub(super) fn act(
    kind: u8,
    i: usize,
    prev: &[u8],
    pe: &[u8],
    buffers: &mut StepBuffers<'_>,
    state: &PredatorPreyState,
) {
    let hunts = kind == PREDATOR;
    let (food, reproduce_pct) = if hunts {
        (HERBIVORE, state.predator_reproduce_pct)
    } else {
        (GRASS, state.herbivore_reproduce_pct)
    };
    let walkable = |tile| tile == EMPTY || hunts && tile == GRASS;
    if let Some(d) = find(i, prev, buffers.reserved, |tile| tile == food) {
        place(buffers, d, kind, state.starve_ticks);
        if crate::behavior_random::rng().gen_range(0..100) < reproduce_pct {
            buffers.next[i] = kind;
            buffers.energy[i] = state.starve_ticks;
            buffers.force_activate.push(i);
        } else {
            buffers.next[i] = EMPTY;
        }
        if hunts {
            buffers.eaten[d] = true;
            burst(d, buffers.bursts);
        }
        return;
    }
    let energy = pe[i].saturating_sub(1);
    if let Some(d) = find(i, prev, buffers.reserved, walkable) {
        if energy > 0 {
            place(buffers, d, kind, energy);
        }
        buffers.next[i] = EMPTY;
    } else if energy > 0 {
        buffers.next[i] = kind;
        buffers.energy[i] = energy;
    }
}

fn place(buffers: &mut StepBuffers<'_>, index: usize, tile: u8, energy: u8) {
    buffers.next[index] = tile;
    buffers.energy[index] = energy;
    buffers.reserved[index] = true;
}

fn find(i: usize, prev: &[u8], reserved: &[bool], f: impl Fn(u8) -> bool) -> Option<usize> {
    let mut neighbors = surrounding_tiles(i % GRID_WIDTH, i / GRID_WIDTH).collect::<Vec<_>>();
    neighbors.shuffle(&mut crate::behavior_random::rng());
    neighbors
        .into_iter()
        .find(|index| !reserved[*index] && f(prev[*index]))
}

fn burst(index: usize, out: &mut Vec<usize>) {
    out.push(index);
    out.extend(cardinal_tiles(index % GRID_WIDTH, index / GRID_WIDTH));
}

/// Each tile's trigger from its change, and an activation for every tile a kill or a birth
/// `accents`, unless its animal has just gone.
pub(super) fn triggers<'a>(
    prev: &[u8],
    next: &[u8],
    accents: impl IntoIterator<Item = &'a usize>,
) -> Vec<TileTriggerType> {
    let mut triggers = (0..TILE_COUNT)
        .map(|index| transition_trigger(prev[index], next[index]))
        .collect::<Vec<_>>();
    for index in accents {
        if triggers[*index] != TileTriggerType::Deactivate {
            triggers[*index] = TileTriggerType::Activate;
        }
    }
    triggers
}

fn transition_trigger(previous: u8, next: u8) -> TileTriggerType {
    match (previous, next) {
        (HERBIVORE | PREDATOR, EMPTY | GRASS) => TileTriggerType::Deactivate,
        (_, HERBIVORE | PREDATOR) if previous != next => TileTriggerType::Activate,
        (EMPTY, EMPTY) => TileTriggerType::None,
        _ => TileTriggerType::Stable,
    }
}

pub(super) fn reseed_extinct(state: &mut PredatorPreyState) -> Vec<usize> {
    let mut activated = Vec::new();
    if state.tiles.iter().all(|tile| *tile == EMPTY) {
        return starter(state);
    }
    if !state.tiles.contains(&HERBIVORE) {
        if let Some(index) = seed_one(state, HERBIVORE) {
            activated.push(index);
        }
    }
    if state.tiles.contains(&HERBIVORE) && !state.tiles.contains(&PREDATOR) {
        if let Some(index) = seed_one(state, PREDATOR) {
            activated.push(index);
        }
    }
    activated
}

/// Places one animal on a random grass or empty tile, never on one whose kill-burst accent is
/// still sounding, so the accent's Off at the next step is not lost under the new animal.
fn seed_one(state: &mut PredatorPreyState, tile: u8) -> Option<usize> {
    let open = (0..TILE_COUNT)
        .filter(|index| {
            matches!(state.tiles[*index], GRASS | EMPTY) && !state.accents.contains(index)
        })
        .collect::<Vec<_>>();
    if open.is_empty() {
        return None;
    }
    let index = open[crate::behavior_random::rng().gen_range(0..open.len())];
    state.tiles[index] = tile;
    state.energy[index] = state.starve_ticks;
    Some(index)
}

pub(super) fn starter(state: &mut PredatorPreyState) -> Vec<usize> {
    state.tiles.fill(EMPTY);
    state.energy.fill(0);
    for index in 0..TILE_COUNT.min(6) {
        state.tiles[index] = GRASS;
    }
    let mut activated = Vec::new();
    if let Some(index) = seed_one(state, HERBIVORE) {
        activated.push(index);
    }
    if let Some(index) = seed_one(state, PREDATOR) {
        activated.push(index);
    }
    activated
}
