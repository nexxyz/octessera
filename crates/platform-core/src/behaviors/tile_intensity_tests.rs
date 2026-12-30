//! Over every behavior: a lit tile is never silent, and a behavior without a strength of its own plays
//! every tile at the default.
use super::NativeBehavior;
use crate::behavior::{BehaviorConfigItemType, BehaviorContext, DeviceInput};
use crate::behavior_random::{LayerRandom, RandomSeed};
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::DEFAULT_TILE_INTENSITY;
use serde_json::{json, Value};

/// The behaviors whose world holds no strength when a tile lights.
const WITHOUT_STRENGTH: &[&str] = &[
    "ant",
    "brain",
    "breaks",
    "cadence",
    "canon",
    "chords",
    "clave",
    "contour",
    "coral",
    "crystal_growth",
    "cyclic",
    "dla",
    "euclid",
    "fills",
    "forest_fire",
    "fractal_explorer",
    "gravity",
    "groove",
    "ising",
    "keys",
    "kuramoto",
    "life",
    "maze_growth",
    "motif",
    "none",
    "ostinato",
    "phrase",
    "physarum",
    "polyrhythm",
    "shapes",
    "twinkle",
    "vines",
    "weave",
];
/// The behaviors that give their tiles intensities of their own; each has a test beside it of what
/// plays louder.
const WITH_STRENGTH: &[&str] = &[
    "blockout",
    "boids",
    "bounce",
    "bubbles",
    "cracks",
    "ink",
    "lava_lamp",
    "lightning",
    "orbit",
    "pong",
    "predator_prey",
    "raindrops",
    "reaction_diffusion",
    "rivers",
    "sand_ripples",
    "spectrum",
    "volumes",
    "wave",
    "waveform",
];
/// The behaviors whose tiles play as hard as the player set or pressed them.
const PLAYED_BY_HAND: &[&str] = &["looper", "sequencer"];
const TICKS: usize = 120;

/// The intensities of every lit tile over a seeded run under `config`, with a press now and then.
fn lit_intensities(behavior: NativeBehavior, config: &Value, seed: u64) -> Vec<u8> {
    LayerRandom::for_seed(Some(RandomSeed::Seeded(seed))).scope(|| {
        let mut context = BehaviorContext::new();
        let mut state = behavior.init(config.clone()).unwrap();
        let mut played = Vec::new();
        for tick in 0..TICKS {
            if tick % 10 == 5 {
                let (x, y) = (tick % GRID_WIDTH, tick / 10 % GRID_HEIGHT);
                let press = DeviceInput::GridPress { x, y };
                state = behavior.on_input(state, press, &mut context).unwrap();
            } else {
                state = behavior.on_tick(state, &mut context).unwrap();
            }
            let model = behavior.render_model(&state).unwrap();
            played.extend(
                (0..model.tiles.len())
                    .filter(|index| model.tiles[*index])
                    .map(|index| model.tile_intensity(index % GRID_WIDTH, index / GRID_WIDTH)),
            );
        }
        played
    })
}

/// The default config and every number row at its lowest and highest.
fn configs(behavior: NativeBehavior) -> Vec<Value> {
    let state = behavior.init(json!({})).unwrap();
    let mut configs = vec![json!({})];
    for item in behavior.config_menu(&state).unwrap().unwrap_or_default() {
        if item.item_type == BehaviorConfigItemType::Number {
            configs.extend([item.min, item.max].map(|value| json!({ item.key.as_str(): value })));
        }
    }
    configs
}

#[test]
fn a_lit_tile_is_never_silent_and_a_behavior_without_strengths_plays_at_the_default() {
    for behavior in NativeBehavior::ALL {
        let id = behavior.id();
        if PLAYED_BY_HAND.contains(&id) {
            continue;
        }
        for config in configs(behavior) {
            for seed in 1..=3 {
                let played = lit_intensities(behavior, &config, seed);
                assert!(!played.contains(&0), "{id} {config} silences a lit tile");
                assert!(
                    !WITHOUT_STRENGTH.contains(&id)
                        || played
                            .iter()
                            .all(|played| *played == DEFAULT_TILE_INTENSITY),
                    "{id} {config} has intensities of its own"
                );
            }
        }
    }
}

#[test]
fn every_behavior_is_in_exactly_one_of_the_lists() {
    for behavior in NativeBehavior::ALL {
        let id = behavior.id();
        let lists = [WITH_STRENGTH, WITHOUT_STRENGTH, PLAYED_BY_HAND];
        let listed = lists.iter().filter(|list| list.contains(&id)).count();
        assert_eq!(
            listed, 1,
            "`{id}` is in {listed} lists of tile_intensity_tests.rs: put it in WITH_STRENGTH if it \
             gives its tiles intensities of its own, with a test beside it of what plays louder, or \
             in WITHOUT_STRENGTH if they all play at 96"
        );
    }
}
