//! Clear Grid, over every behavior that lists it: the grid empties at once and keeps its settings,
//! the next step ends the notes of the tiles that were lit, and with no new arrivals it stays empty.
use super::native_impl::config_items::CLEAR_GRID;
use super::{NativeBehavior, NativeBehaviorState};
use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorConfigItemType, BehaviorContext, DeviceInput,
    TileTriggerType,
};
use serde_json::{json, Value};

fn rows(behavior: NativeBehavior, state: &NativeBehaviorState) -> Vec<BehaviorConfigItem> {
    behavior.config_menu(state).unwrap().unwrap_or_default()
}

fn clear(behavior: NativeBehavior, state: NativeBehaviorState) -> NativeBehaviorState {
    let action = DeviceInput::BehaviorAction(BehaviorActionInput {
        action_type: CLEAR_GRID.into(),
    });
    let mut context = BehaviorContext::default();
    behavior.on_input(state, action, &mut context).unwrap()
}

fn settings(behavior: NativeBehavior, state: &NativeBehaviorState) -> Vec<Option<Value>> {
    let full = state.full_state().unwrap();
    rows(behavior, state)
        .iter()
        .filter(|row| row.item_type != BehaviorConfigItemType::Action)
        .map(|row| super::world_setting(&full, &row.key).cloned())
        .collect()
}

/// The world with every arrival of its own off and a few tiles pressed.
fn still_world(behavior: NativeBehavior) -> NativeBehaviorState {
    let config = json!({
        "randomTickInterval": 0, "gliderSpawnInterval": 0, "seedInterval": 0,
        "autoSpawnInterval": 0, "spawnInterval": 0, "autoPulseInterval": 0,
        "autoDropInterval": 0, "autoImpulseInterval": 0, "rainPct": 0, "birthChancePct": 0,
    });
    let mut state = behavior.init(config).unwrap();
    let mut context = BehaviorContext::default();
    for (x, y) in [(3, 3), (4, 3), (3, 4), (5, 5)] {
        let press = DeviceInput::GridPress { x, y };
        state = behavior.on_input(state, press, &mut context).unwrap();
        let release = DeviceInput::GridRelease { x, y };
        state = behavior.on_input(state, release, &mut context).unwrap();
    }
    state
}

#[test]
fn clear_grid_empties_the_grid_and_keeps_the_settings() {
    let mut covered = Vec::new();
    for behavior in NativeBehavior::ALL {
        let id = behavior.id();
        let state = still_world(behavior);
        if !rows(behavior, &state)
            .iter()
            .any(|row| row.key == CLEAR_GRID)
        {
            continue;
        }
        covered.push(id);
        let lit = behavior.render_model(&state).unwrap().tiles;
        assert!(lit.iter().any(|tile| *tile), "{id} starts with a lit tile");
        let kept = settings(behavior, &state);

        let mut state = clear(behavior, state);
        let model = behavior.render_model(&state).unwrap();
        assert!(model.tiles.iter().all(|tile| !*tile), "{id}");
        assert_eq!(settings(behavior, &state), kept, "{id}");
        if let Some(triggers) = model.trigger_types {
            for (tile, lit) in lit.iter().enumerate() {
                let ends = triggers[tile] == TileTriggerType::Deactivate;
                assert_eq!(ends, *lit, "{id} tile {tile}");
            }
        }
        for step in 0..12 {
            let mut context = BehaviorContext::default();
            state = behavior.on_tick(state, &mut context).unwrap();
            let tiles = behavior.render_model(&state).unwrap().tiles;
            assert!(tiles.iter().all(|tile| !*tile), "{id} step {step}");
        }
    }
    assert_eq!(
        covered,
        [
            "life",
            "sequencer",
            "brain",
            "twinkle",
            "ant",
            "bounce",
            "bubbles",
            "shapes",
            "ink",
            "raindrops",
            "reaction_diffusion",
            "rivers",
            "wave",
        ]
    );
}
