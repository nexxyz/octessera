//! Every Build option at its minimum, one step and a tenth of its range above it, its default
//! and maximum and halfway between: the tile frames of a few hundred ticks on each of five seeded
//! streams and one unseeded one, untouched and after one press, must change from value to value on
//! at least one stream and, on each, must neither stay empty, nearly fill the grid for half the
//! time, barely move, nor freeze or settle into a loop of 32 ticks or fewer.
use super::{behavior_catalog, get_native_behavior, NativeBehavior};
use crate::behavior::{
    BehaviorConfigItem, BehaviorConfigItemType, BehaviorContext, DeviceInput, TileTriggerType,
};
use crate::behavior_random::{stream_seed, LayerRandom, RandomSeed, RANDOM_DOMAIN_BUILD};
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use serde_json::{json, Map, Value};

mod expected;

const TICKS: usize = 300;
const PRESS_TICK: usize = 12;
/// Layer 0's Build streams for five odd Seeds, as the runtime derives them, and one unseeded
/// stream, whose seed the runtime draws from OS randomness: it differs from a seeded one where a
/// behavior asks whether its layer is seeded (pattern hashes, Twinkle's transport reset).
fn seeds() -> [RandomSeed; 6] {
    let stream = |seed| stream_seed(seed, RANDOM_DOMAIN_BUILD, 0);
    [
        RandomSeed::Seeded(stream(7)),
        RandomSeed::Seeded(stream(1)),
        RandomSeed::Seeded(stream(3)),
        RandomSeed::Seeded(stream(5)),
        RandomSeed::Seeded(stream(9)),
        RandomSeed::Unseeded(stream_seed(0, RANDOM_DOMAIN_BUILD ^ (1 << 8), 0)),
    ]
}
/// The tile every pressed run taps, then corners and edges a game or full world may be using.
const PRESS_TILES: [(usize, usize); 5] = [(3, 4), (0, 0), (7, 0), (0, 7), (7, 7)];
const TILES: usize = GRID_WIDTH * GRID_HEIGHT;
const SATURATED: usize = TILES - 5;
const FROZEN_BELOW: usize = 4;
const LONGEST_LOOP: usize = 32;
/// Rhythm and musical patterns repeat by design: only loops this short count against them, and
/// they may hold a page, but they too must toggle `FEWEST_TOGGLED` tiles.
const LONGEST_PATTERN_LOOP: usize = 8;
const PATTERN_CATEGORIES: &[&str] = &["rhythm", "musical"];
/// The tail must change a tile in one frame of ten and toggle at least this many tiles.
const ACTIVE_SHARE: usize = 10;
const FEWEST_TOGGLED: usize = 6;
const FAIR_SHARE: usize = 10;
const PLAY_FAMILY: &[&str] = &["none", "keys", "looper", "sequencer"];
/// Marks a finding at `tenth_up`.
const TENTH_UP: &str = "(a tenth up)";

#[derive(PartialEq)]
struct Frame {
    tiles: Vec<bool>,
    colors: Option<Vec<[u8; 3]>>,
    triggers: Option<Vec<TileTriggerType>>,
}

type Frames = Vec<Frame>;

fn frame(behavior: NativeBehavior, state: &super::NativeBehaviorState) -> Frame {
    let model = behavior.render_model(state).unwrap();
    Frame {
        tiles: model.tiles,
        colors: model.tile_colors,
        triggers: model.trigger_types,
    }
}

/// The frames of `TICKS` ticks, plus one at the press tick; with `press`, that frame shows a tap
/// on one tile while it is held.
fn run(
    behavior: NativeBehavior,
    config: Value,
    press: Option<(usize, usize)>,
    seed: RandomSeed,
) -> Frames {
    let mut random = LayerRandom::for_seed(Some(seed));
    random.scope(|| {
        let mut context = BehaviorContext::new(120.0);
        let mut state = behavior.init(config).unwrap();
        let mut frames = Vec::with_capacity(TICKS + 1);
        for tick in 0..TICKS {
            if tick == PRESS_TICK {
                if let Some((x, y)) = press {
                    let input = DeviceInput::GridPress { x, y };
                    state = behavior.on_input(state, input, &mut context).unwrap();
                }
                frames.push(frame(behavior, &state));
                if let Some((x, y)) = press {
                    let input = DeviceInput::GridRelease { x, y };
                    state = behavior.on_input(state, input, &mut context).unwrap();
                }
            }
            state = behavior.on_tick(state, &mut context).unwrap();
            frames.push(frame(behavior, &state));
        }
        frames
    })
}

fn lit(frame: &Frame) -> usize {
    frame.tiles.iter().filter(|tile| **tile).count()
}

fn distinct_frames(frames: &[Frame]) -> usize {
    let mut distinct: Vec<&Frame> = Vec::new();
    for frame in frames {
        if !distinct.contains(&frame) {
            distinct.push(frame);
        }
    }
    distinct.len()
}

/// The shortest period, of at most `longest` ticks, the frames repeat with.
fn loop_period(frames: &[Frame], longest: usize) -> Option<usize> {
    (1..=longest).find(|period| frames[*period..].iter().zip(frames).all(|(a, b)| a == b))
}

/// Fewer than one frame in `ACTIVE_SHARE` changes a tile, or `too_few_toggle`.
fn barely_moves(frames: &[Frame]) -> bool {
    let changing = frames
        .windows(2)
        .filter(|pair| pair[0].tiles != pair[1].tiles)
        .count();
    changing * ACTIVE_SHARE < frames.len() - 1 || too_few_toggle(frames)
}

/// Fewer than `FEWEST_TOGGLED` tiles ever change.
fn too_few_toggle(frames: &[Frame]) -> bool {
    let toggled = (0..TILES)
        .filter(|tile| {
            frames
                .iter()
                .any(|frame| frame.tiles[*tile] != frames[0].tiles[*tile])
        })
        .count();
    toggled < FEWEST_TOGGLED
}

/// More than half of the frames nearly fill the grid.
fn mostly_full(frames: &[Frame]) -> bool {
    frames
        .iter()
        .filter(|frame| lit(frame) >= SATURATED)
        .count()
        * 2
        > frames.len()
}

/// What a frame plays: its lit tiles and triggers, not its display-only colors.
fn sounds_alike(a: &Frame, b: &Frame) -> bool {
    a.tiles == b.tiles && a.triggers == b.triggers
}

/// Two runs differ when their lit counts or a fair share of their frames sound different.
fn differ(a: &Frames, b: &Frames) -> bool {
    let total = |frames: &Frames| frames.iter().map(lit).sum::<usize>();
    let changed = a.iter().zip(b).filter(|(a, b)| !sounds_alike(a, b)).count();
    total(a).abs_diff(total(b)) >= a.len() || changed * FAIR_SHARE >= a.len()
}

/// The values each option is run at: minimum, default and maximum, and the points halfway between.
fn sweep_values(item: &BehaviorConfigItem, default: Option<&Value>) -> Vec<Value> {
    let mut values = match item.item_type {
        BehaviorConfigItemType::Number => {
            let (min, max) = (item.min.unwrap() as i64, item.max.unwrap() as i64);
            let middle = default.and_then(Value::as_i64).unwrap_or((min + max) / 2);
            let step = item.step.unwrap_or(1).max(1) as i64;
            let between = |a: i64, b: i64| min + ((a + b) / 2 - min) / step * step;
            [min, between(min, middle), middle, between(middle, max), max]
                .map(|value| json!(value))
                .to_vec()
        }
        BehaviorConfigItemType::Bool => vec![json!(false), json!(true)],
        BehaviorConfigItemType::Enum => item
            .options
            .iter()
            .flatten()
            .map(|option| json!(option))
            .collect(),
        BehaviorConfigItemType::Action => Vec::new(),
    };
    values.dedup();
    values
}

/// One step above a number option's minimum, where an Off at the minimum turns on: checked for a
/// live world, but not compared with its neighbors, which a single step need not audibly change.
fn above_min(item: &BehaviorConfigItem) -> Option<Value> {
    let BehaviorConfigItemType::Number = item.item_type else {
        return None;
    };
    let (min, max) = (item.min? as i64, item.max? as i64);
    let step = item.step.unwrap_or(1).max(1) as i64;
    (min + step <= max).then(|| json!(min + step))
}

/// A tenth of a number option's range above its minimum, rounded down to its step: checked for a
/// live world like `above_min`, so a dead zone wider than one step shows, each finding there
/// listed under a measured reason.
fn tenth_up(item: &BehaviorConfigItem) -> Option<Value> {
    let BehaviorConfigItemType::Number = item.item_type else {
        return None;
    };
    let (min, max) = (item.min? as i64, item.max? as i64);
    let step = item.step.unwrap_or(1).max(1) as i64;
    Some(json!(min + ((max - min) / 10).max(step) / step * step))
}

fn config_with(defaults: &Map<String, Value>, key: &str, value: &Value) -> Value {
    let mut config = defaults.clone();
    config.insert(key.into(), value.clone());
    Value::Object(config)
}

fn menu_defaults(behavior: NativeBehavior, menu: &[BehaviorConfigItem]) -> Map<String, Value> {
    let state = behavior.init(Value::Null).unwrap();
    let saved = behavior.serialize(&state).unwrap();
    menu.iter()
        .filter_map(|item| Some((item.key.clone(), saved.get(&item.key)?.clone())))
        .collect()
}

/// What the sweep saw for one behavior, one line per finding. Life's Spawn Interval and Spawn
/// Step time a spawning its default Spawn Count 0 turns off, so they are swept with it on.
fn sweep_findings(id: &str) -> Vec<String> {
    match id {
        "life" => {
            let mut findings =
                sweep_options(id, &[], &["randomCellsPerTick", "gliderSpawnInterval"], "");
            findings.extend(sweep_options(
                id,
                &[("randomCellsPerTick", 2), ("randomTickInterval", 4)],
                &["randomTickInterval", "spawnStep", "gliderSpawnInterval"],
                "at randomCellsPerTick=2 randomTickInterval=4 ",
            ));
            findings
        }
        "cyclic" => {
            let mut findings = sweep_options(id, &[], &[], "");
            findings.extend(sweep_options(
                id,
                &[("threshold", 1)],
                &["states", "range"],
                "at threshold=1 ",
            ));
            findings
        }
        _ => sweep_options(id, &[], &[], ""),
    }
}

/// Sweeps the named options (all when `only` is empty) from defaults changed by `overrides`.
fn sweep_options(id: &str, overrides: &[(&str, i64)], only: &[&str], tag: &str) -> Vec<String> {
    let behavior = get_native_behavior(id).unwrap();
    let menu = behavior
        .config_menu(&behavior.init(Value::Null).unwrap())
        .unwrap()
        .unwrap_or_default();
    let mut defaults = menu_defaults(behavior, &menu);
    for (key, value) in overrides {
        defaults.insert((*key).into(), json!(value));
    }
    let play = PLAY_FAMILY.contains(&id);
    let pattern = behavior_catalog()
        .iter()
        .any(|entry| entry.id == id && PATTERN_CATEGORIES.contains(&entry.category_id));
    let longest_loop = if pattern {
        LONGEST_PATTERN_LOOP
    } else {
        LONGEST_LOOP
    };
    let mut findings = Vec::new();
    let mut find = |text: String| {
        let text = format!("{id}: {tag}{text}");
        if !findings.contains(&text) {
            findings.push(text);
        }
    };
    let base = Value::Object(defaults.clone());
    let untouched = run(behavior, base.clone(), None, seeds()[0]);
    let pressed = |tile| run(behavior, base.clone(), Some(tile), seeds()[0]);
    if !play
        && overrides.is_empty()
        && PRESS_TILES.into_iter().all(|tile| {
            pressed(tile)
                .iter()
                .zip(&untouched)
                .all(|(a, b)| sounds_alike(a, b))
        })
    {
        find("a press changes nothing".into());
    }
    for item in menu
        .iter()
        .filter(|item| only.is_empty() || only.contains(&item.key.as_str()))
    {
        let key = item.key.as_str();
        let values = sweep_values(item, defaults.get(key));
        let probe = above_min(item).filter(|value| !values.contains(value));
        let tenth =
            tenth_up(item).filter(|value| !values.contains(value) && probe != Some(value.clone()));
        let mut traces = Vec::new();
        for value in values.iter().chain(&probe).chain(&tenth) {
            let config = config_with(&defaults, key, value);
            let shown = match tenth.as_ref() == Some(value) {
                true => format!("{value} {TENTH_UP}"),
                false => value.to_string(),
            };
            let mut runs = Vec::new();
            for seed in seeds() {
                let untouched = run(behavior, config.clone(), None, seed);
                let pressed = run(behavior, config.clone(), Some(PRESS_TILES[0]), seed);
                for (label, frames) in [("untouched", &untouched), ("pressed", &pressed)] {
                    if play && label == "untouched" {
                        continue;
                    }
                    let tail = &frames[frames.len() / 2..];
                    if frames.iter().all(|frame| lit(frame) == 0) {
                        find(format!("{key}={shown} {label} stays empty"));
                    } else if mostly_full(tail) {
                        find(format!("{key}={shown} {label} saturates"));
                    } else if !play && tail.iter().all(|frame| lit(frame) == 0) {
                        find(format!("{key}={shown} {label} dies out"));
                    } else if let Some(period) =
                        loop_period(tail, longest_loop).filter(|period| !play && *period > 1)
                    {
                        find(format!("{key}={shown} {label} loops every {period} ticks"));
                    } else if !play && distinct_frames(tail) < FROZEN_BELOW {
                        find(format!("{key}={shown} {label} freezes"));
                    } else if !play && pattern && too_few_toggle(tail)
                        || !play && !pattern && barely_moves(tail)
                    {
                        find(format!("{key}={shown} {label} barely moves"));
                    }
                }
                runs.push((untouched, pressed));
            }
            if values.contains(value) {
                traces.push((value, runs));
            }
        }
        for pair in traces.windows(2) {
            let [(previous, previous_runs), (value, runs)] = pair else {
                unreachable!()
            };
            let same = |a: &Frames, b: &Frames| match play {
                true => a.iter().zip(b).all(|(a, b)| sounds_alike(a, b)),
                false => !differ(a, b),
            };
            let all_same = runs
                .iter()
                .zip(previous_runs)
                .all(|((u, p), (pu, pp))| same(u, pu) && same(p, pp));
            if all_same {
                find(format!("{key}={previous} and {value} play the same"));
            }
        }
    }
    findings
}

#[test]
fn every_build_option_changes_the_world_and_keeps_it_alive() {
    let expected = expected::EXPECTED
        .iter()
        .flat_map(|(_, texts)| texts.iter().copied())
        .collect::<Vec<_>>();
    let mut unexpected = Vec::new();
    let mut seen = vec![false; expected.len()];
    for entry in behavior_catalog() {
        for finding in sweep_findings(entry.id) {
            match expected.iter().position(|text| *text == finding) {
                Some(index) => seen[index] = true,
                None => unexpected.push(finding),
            }
        }
    }
    let stale = expected
        .iter()
        .zip(seen)
        .filter(|(_, seen)| !seen)
        .map(|(text, _)| *text)
        .collect::<Vec<_>>();
    assert!(
        unexpected.is_empty(),
        "{}",
        unexpected.join(
            "
"
        )
    );
    assert!(
        stale.is_empty(),
        "no longer found:
{}",
        stale.join(
            "
"
        )
    );
}
