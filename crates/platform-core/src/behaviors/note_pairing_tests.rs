use super::{get_native_behavior, list_native_behavior_ids, NativeBehavior};
use crate::behavior::{BehaviorActionInput, BehaviorConfigItemType, DeviceInput};
use crate::behavior_random::RandomSeed;
use crate::engine::{NativeLayerEngine, NativeLayerEngineConfig};
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::{
    AxisStrategy, InterpretationEventProfile, InterpretationProfile, InterpretationStateProfile,
    TickStrategy, TileTriggerKind,
};
use crate::mapping::default_mapping_config;
use crate::transforms::{GlobalSoundConfig, VelocityCurve};
use serde_json::Value;

const STEPS: usize = 400;
const SEEDS: u64 = 3;
const TILE_COUNT: usize = GRID_WIDTH * GRID_HEIGHT;
/// Behaviors whose one-step accents (Predator Prey's kill bursts on empty tiles, Kuramoto's wraps
/// that land past the flash window) start on a dark tile and end on the next step.
const NEXT_STEP_OFFS: &[&str] = &["kuramoto", "predator_prey"];

fn engine(behavior: NativeBehavior, seed: u64) -> NativeLayerEngine {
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
        mapping_config: default_mapping_config(),
        global_sound: GlobalSoundConfig {
            velocity_scale_pct: 100,
            velocity_curve: VelocityCurve::Linear,
        },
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
                for intent in engine.on_input_result(input).unwrap().live_tiles {
                    track(&mut dark_steps, intent.x, intent.y, intent.kind);
                }
            }
        }
        let mut played = Vec::new();
        let result = engine
            .tick_filtered(|intent| {
                played.push((intent.x, intent.y, intent.kind));
                true
            })
            .unwrap();
        for (x, y, kind) in played {
            track(&mut dark_steps, x, y, kind);
        }
        for intent in result.live_tiles {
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
