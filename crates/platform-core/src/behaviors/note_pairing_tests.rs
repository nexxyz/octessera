use super::{get_native_behavior, list_native_behavior_ids, NativeBehavior};
use crate::behavior::BehaviorContext;
use crate::behavior_random::LayerRandom;
use crate::grid::{GRID_HEIGHT, GRID_WIDTH};
use crate::interpretation::{
    interpret_grid_step, AxisStrategy, GridSnapshot, InterpretationEventProfile,
    InterpretationProfile, InterpretationStateProfile, TickStrategy, TileTriggerKind,
};
use serde_json::Value;

const STEPS: usize = 400;
const SEEDS: u64 = 3;

fn event_profile() -> InterpretationProfile {
    InterpretationProfile {
        id: "pairing".into(),
        event: InterpretationEventProfile { enabled: true },
        state: InterpretationStateProfile {
            enabled: false,
            tick: TickStrategy::WholeGridTransitions,
        },
        x: AxisStrategy::Ignore,
        y: AxisStrategy::Ignore,
    }
}

fn snapshot(behavior: NativeBehavior, state: &super::NativeBehaviorState) -> GridSnapshot {
    let model = behavior.render_model(state).unwrap();
    GridSnapshot {
        width: GRID_WIDTH,
        height: GRID_HEIGHT,
        tiles: model.tiles,
        trigger_types: model.trigger_types,
    }
}

/// Activates of one default run whose tile stayed dark for a second step without a Deactivate,
/// which leaves a note on a Hold instrument sounding forever.
fn unpaired_activates(behavior: NativeBehavior, seed: u64) -> usize {
    LayerRandom::new(Some(seed)).scope(|| {
        let profile = event_profile();
        let mut context = BehaviorContext::new();
        let mut state = behavior.init(Value::Null).unwrap();
        let mut previous = snapshot(behavior, &state);
        let mut dark_steps: [Option<usize>; GRID_WIDTH * GRID_HEIGHT] =
            [None; GRID_WIDTH * GRID_HEIGHT];
        let mut unpaired = 0;
        for _ in 0..STEPS {
            state = behavior.on_tick(state, &mut context).unwrap();
            let next = snapshot(behavior, &state);
            for intent in interpret_grid_step(&previous, &next, &profile, false) {
                let index = intent.y * GRID_WIDTH + intent.x;
                dark_steps[index] = (intent.kind == TileTriggerKind::Activate).then_some(0);
            }
            for (index, lit) in next.tiles.iter().enumerate() {
                dark_steps[index] = dark_steps[index].map(|steps| if *lit { 0 } else { steps + 1 });
                if dark_steps[index] > Some(1) {
                    unpaired += 1;
                    dark_steps[index] = None;
                }
            }
            previous = next;
        }
        unpaired
    })
}

#[test]
fn every_activate_ends_with_a_deactivate_when_its_tile_goes_dark() {
    let failures = list_native_behavior_ids()
        .iter()
        .filter_map(|id| {
            let behavior = get_native_behavior(id).unwrap();
            let unpaired: usize = (0..SEEDS)
                .map(|seed| unpaired_activates(behavior, seed))
                .sum();
            (unpaired > 0).then(|| format!("{id}: {unpaired}"))
        })
        .collect::<Vec<_>>();
    assert!(failures.is_empty(), "unpaired Activates: {failures:?}");
}
