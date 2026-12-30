use super::{get_native_behavior, list_native_behavior_ids, NativeBehavior};
use crate::behavior::{BehaviorActionInput, BehaviorConfigItemType, DeviceInput};
use crate::behavior_random::RandomSeed;
use crate::engine::{NativeLayerEngine, NativeLayerEngineConfig};
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::{
    AxisStrategy, InterpretationEventProfile, InterpretationProfile, InterpretationStateProfile,
    TickStrategy, TileTriggerKind,
};
use crate::mapping::{default_mapping_config, MappingConfig};
use serde_json::Value;

const STEPS: usize = 400;
const SEEDS: u64 = 3;
const TILE_COUNT: usize = GRID_WIDTH * GRID_HEIGHT;
/// Behaviors whose one-step accents (Predator Prey's kill bursts on empty tiles, Kuramoto's wraps
/// that land past the flash window) start on a dark tile and end on the next step.
const NEXT_STEP_OFFS: &[&str] = &["kuramoto", "predator_prey"];

fn engine(behavior: NativeBehavior, seed: u64) -> NativeLayerEngine {
    engine_mapped(behavior, seed, default_mapping_config())
}

fn engine_mapped(behavior: NativeBehavior, seed: u64, mapping: MappingConfig) -> NativeLayerEngine {
    NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior,
        behavior_config: Value::Null,
        interpretation_profile: InterpretationProfile {
            id: "pairing".into(),
            event: InterpretationEventProfile { enabled: true },
            state: InterpretationStateProfile {
                enabled: false,
                tick: TickStrategy::WholeGridTransitions,
            },
            x: AxisStrategy::Ignore,
            y: AxisStrategy::Ignore,
        },
        mapping_config: mapping,
        layer_index: 0,
        random_seed: Some(RandomSeed::Seeded(seed)),
    })
    .unwrap()
}

/// A tap on a tile or one of the behavior's actions, picked from `roll`.
fn input(behavior: NativeBehavior, engine: &NativeLayerEngine, roll: u64) -> Vec<DeviceInput> {
    let actions: Vec<String> = behavior
        .config_menu(engine.state())
        .unwrap()
        .unwrap_or_default()
        .into_iter()
        .filter(|item| item.item_type == BehaviorConfigItemType::Action)
        .map(|item| item.key)
        .collect();
    let pick = (roll >> 8) as usize;
    if !actions.is_empty() && roll.is_multiple_of(4) {
        let action_type = actions[pick % actions.len()].clone();
        return vec![DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type,
        })];
    }
    let (x, y) = (pick % GRID_WIDTH, (pick / GRID_WIDTH) % GRID_HEIGHT);
    vec![
        DeviceInput::GridPress { x, y },
        DeviceInput::GridRelease { x, y },
    ]
}

/// Stops the transport or turns Scan on and off again, each with the drain that ends every note.
fn stop_or_turn_scan(engine: &mut NativeLayerEngine, roll: u64) {
    engine.forget_drained_notes();
    if roll.is_multiple_of(2) {
        engine.reset_transport_phase();
        return;
    }
    let direct = engine.interpretation_profile().clone();
    let mut scanning = direct.clone();
    scanning.state.enabled = true;
    scanning.state.tick = TickStrategy::ScanColumnActive {
        sections: None,
        direction: Default::default(),
        repeat_mapping: false,
    };
    engine.set_interpretation_profile(scanning);
    engine.play_step(None, |_| true).unwrap();
    engine.forget_drained_notes();
    engine.set_interpretation_profile(direct);
}

/// Activates of one default run, every step played as the engine plays it, whose tile stayed
/// dark longer than `allowed_dark_steps` without a Deactivate, which leaves a note on a Hold
/// instrument sounding forever. With `taps`, a random tap or action comes before some steps.
fn unpaired_activates(
    behavior: NativeBehavior,
    seed: u64,
    taps: bool,
    allowed_dark_steps: usize,
) -> usize {
    let mut engine = engine(behavior, seed);
    let mut roll = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut dark_steps: [Option<usize>; TILE_COUNT] = [None; TILE_COUNT];
    let mut unpaired = 0;
    let track = |dark_steps: &mut [Option<usize>; TILE_COUNT], x: usize, y: usize, kind| {
        let index = y * GRID_WIDTH + x;
        match kind {
            TileTriggerKind::Activate => dark_steps[index] = Some(0),
            TileTriggerKind::Deactivate => dark_steps[index] = None,
            _ => {}
        }
    };
    for _ in 0..STEPS {
        roll ^= roll << 13;
        roll ^= roll >> 7;
        roll ^= roll << 17;
        if taps && roll.is_multiple_of(3) {
            for input in input(behavior, &engine, roll) {
                for intent in engine.on_input_result(input, None).unwrap().live_tiles {
                    track(&mut dark_steps, intent.x, intent.y, intent.kind);
                }
            }
        }
        if taps && roll % 5 == 4 {
            stop_or_turn_scan(&mut engine, roll);
            dark_steps = [None; TILE_COUNT];
        }
        if taps && roll % 5 < 3 {
            // The layer's own step, over a world that stands still.
            let result = engine.play_step(None, |_| true).unwrap();
            for intent in result.event_intents.iter().flatten() {
                track(&mut dark_steps, intent.x, intent.y, intent.kind);
            }
        }
        engine.set_heard(roll.to_le_bytes().map(|value| value / 2));
        let result = engine.tick().unwrap();
        for intent in result.event_intents.iter().flatten() {
            track(&mut dark_steps, intent.x, intent.y, intent.kind);
        }
        for (index, lit) in result.model.tiles.iter().enumerate() {
            dark_steps[index] = dark_steps[index].map(|steps| if *lit { 0 } else { steps + 1 });
            if dark_steps[index] > Some(allowed_dark_steps) {
                unpaired += 1;
                dark_steps[index] = None;
            }
        }
    }
    unpaired
}

fn failures(taps: bool) -> Vec<String> {
    list_native_behavior_ids()
        .iter()
        .filter_map(|id| {
            let behavior = get_native_behavior(id).unwrap();
            let allowed = usize::from(NEXT_STEP_OFFS.contains(id));
            let unpaired: usize = (0..SEEDS)
                .map(|seed| unpaired_activates(behavior, seed, taps, allowed))
                .sum();
            (unpaired > 0).then(|| format!("{id}: {unpaired}"))
        })
        .collect()
}

#[test]
fn every_activate_ends_with_a_deactivate_when_its_tile_goes_dark() {
    let failures = failures(false);
    assert!(failures.is_empty(), "unpaired Activates: {failures:?}");
}

#[test]
fn taps_and_actions_between_steps_leave_no_note_without_its_deactivate() {
    let failures = failures(true);
    assert!(failures.is_empty(), "unpaired Activates: {failures:?}");
}

/// Behaviors that hold a tile's note while it stays lit, which play no second On over it: the
/// ones that light tiles below the level that plays them, and Physarum's agents entering a
/// sounding trail. Every other behavior may strike a sounding tile again, as a Pong ball hits a
/// paddle, and ends each strike.
const HOLDING_PLAYERS: &[&str] = &[
    "wave",
    "orbit",
    "ink",
    "reaction_diffusion",
    "rivers",
    "physarum",
    "lava_lamp",
];

/// Steps of one run, with a random tap or action before some, whose Off came with no On of its
/// tile left to end, live keys included, or, where `holds`, whose On came at a step while one
/// sounded. A live key strikes its tile whether or not it sounds. With `still`, the layer plays a
/// step of its own, over a world that stands still, between some inputs and the next step.
fn unmatched_notes(behavior: NativeBehavior, seed: u64, holds: bool, still: bool) -> Vec<String> {
    let mut engine = engine(behavior, seed);
    let mut roll = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut sounding = [0; TILE_COUNT];
    let mut unmatched = Vec::new();
    type Sounding = [usize; TILE_COUNT];
    let mut follow =
        |sounding: &mut Sounding, step: usize, index: usize, kind, live: bool| match kind {
            TileTriggerKind::Activate if holds && !live && sounding[index] > 0 => {
                unmatched.push(format!("step {step} tile {index}: second On"))
            }
            TileTriggerKind::Deactivate if sounding[index] == 0 => {
                unmatched.push(format!("step {step} tile {index}: Off without On"))
            }
            TileTriggerKind::Activate => sounding[index] += 1,
            TileTriggerKind::Deactivate => sounding[index] -= 1,
            TileTriggerKind::Stable => {}
        };
    for step in 0..STEPS {
        roll ^= roll << 13;
        roll ^= roll >> 7;
        roll ^= roll << 17;
        if roll.is_multiple_of(3) {
            for input in input(behavior, &engine, roll) {
                for intent in engine.on_input_result(input, None).unwrap().live_tiles {
                    follow(
                        &mut sounding,
                        step,
                        intent.y * GRID_WIDTH + intent.x,
                        intent.kind,
                        true,
                    );
                }
            }
        }
        if still && roll % 5 == 4 {
            stop_or_turn_scan(&mut engine, roll);
            sounding = [0; TILE_COUNT];
        }
        let standing = (still && roll % 5 < 3).then(|| engine.play_step(None, |_| true).unwrap());
        for result in standing.into_iter().chain([engine.tick().unwrap()]) {
            for intent in result.event_intents.iter().flatten() {
                follow(
                    &mut sounding,
                    step,
                    intent.y * GRID_WIDTH + intent.x,
                    intent.kind,
                    false,
                );
            }
        }
    }
    unmatched
}

#[test]
fn no_behavior_sends_an_off_without_its_on_and_holding_players_no_second_on() {
    for id in list_native_behavior_ids() {
        let behavior = get_native_behavior(id).unwrap();
        for (seed, still) in (0..SEEDS).flat_map(|seed| [(seed, false), (seed, true)]) {
            let unmatched = unmatched_notes(behavior, seed, HOLDING_PLAYERS.contains(id), still);
            assert!(
                unmatched.is_empty(),
                "{id} seed {seed}, still {still}: {unmatched:?}"
            );
        }
    }
}

/// Population rows a running world takes in place, the values a sweep turns them through, and
/// the saved field that holds the population the next step reaches.
const LIVE_COUNTS: &[(&str, &str, &[i64], Option<&str>)] = &[
    (
        "boids",
        "flockSize",
        &[24, 2, 18, 1, 12],
        Some("activeCount"),
    ),
    (
        "orbit",
        "particleCount",
        &[16, 2, 12, 1, 8],
        Some("activeCount"),
    ),
    (
        "physarum",
        "agentCount",
        &[32, 2, 24, 1, 20],
        Some("activeCount"),
    ),
    ("bounce", "maxBalls", &[2, 20, 1, 60], Some("maxBalls")),
    ("lava_lamp", "blobCount", &[8, 1, 6, 2, 4], None),
    ("pong", "paddleSize", &[4, 2, 3], Some("paddleSize")),
];

/// A population row turned while the world runs keeps it running and changes it from the next
/// step, and every tile that goes dark, a dropped member's included, has its Off. A tile lit from
/// the start is followed from its first On or Off.
#[test]
fn population_rows_change_the_running_world_with_paired_notes() {
    for (id, key, values, saved) in LIVE_COUNTS {
        let behavior = get_native_behavior(id).unwrap();
        let mut engine = engine(behavior, 1);
        let mut lit = engine.model().unwrap().tiles;
        let mut sounding = lit
            .iter()
            .map(|lit| (!lit).then_some(false))
            .collect::<Vec<_>>();
        for step in 0..120 {
            if step % 20 == 10 {
                let value = Value::from(values[step / 20 % values.len()]);
                assert!(engine.set_behavior_setting(key, &value), "{id} {key}");
            }
            let result = engine.tick().unwrap();
            for intent in result.event_intents.iter().flatten() {
                let index = intent.y * GRID_WIDTH + intent.x;
                match intent.kind {
                    TileTriggerKind::Activate => sounding[index] = Some(true),
                    TileTriggerKind::Deactivate => sounding[index] = Some(false),
                    _ => {}
                }
            }
            for index in 0..TILE_COUNT {
                let darkened = lit[index] && !result.model.tiles[index];
                let held = sounding[index] == Some(true);
                assert!(
                    !(darkened && held),
                    "{id} step {step} tile {index}: dark, still sounding"
                );
            }
            lit = result.model.tiles;
            if let Some(field) = saved.filter(|_| step % 20 == 10) {
                let state = engine.serialized_state().unwrap();
                let set = values[step / 20 % values.len()];
                assert_eq!(state[field], set, "{id} {key}");
            }
        }
    }
}

mod mapped;
