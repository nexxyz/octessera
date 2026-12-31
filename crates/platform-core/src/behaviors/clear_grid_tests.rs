//! Clear Grid, over every behavior that lists it: the grid empties at once and keeps its settings,
//! the next step ends the notes of the tiles that were lit, and with no new arrivals it stays empty.
use super::native_impl::config_items::CLEAR_GRID;
use super::{NativeBehavior, NativeBehaviorState};
use crate::behavior::{
    BehaviorActionInput, BehaviorConfigItem, BehaviorConfigItemType, BehaviorContext, DeviceInput,
    TileTriggerType,
};
use serde_json::{json, Value};

fn rows(state: &NativeBehaviorState) -> Vec<BehaviorConfigItem> {
    state.config_menu()
}

fn clear(state: NativeBehaviorState) -> NativeBehaviorState {
    let action = DeviceInput::BehaviorAction(BehaviorActionInput {
        action_type: CLEAR_GRID.into(),
    });
    let mut context = BehaviorContext::default();
    state.on_input(action, &mut context)
}

fn settings(state: &NativeBehaviorState) -> Vec<Option<Value>> {
    let full = state.full_state().unwrap();
    rows(state)
        .iter()
        .filter(|row| row.item_type != BehaviorConfigItemType::Action)
        .map(|row| full.get(&row.key).cloned())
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
        state = state.on_input(press, &mut context);
        let release = DeviceInput::GridRelease { x, y };
        state = state.on_input(release, &mut context);
    }
    state
}

#[test]
fn clear_grid_empties_the_grid_and_keeps_the_settings() {
    let mut covered = Vec::new();
    for behavior in NativeBehavior::ALL {
        let id = behavior.id();
        let state = still_world(behavior);
        if !rows(&state).iter().any(|row| row.key == CLEAR_GRID) {
            continue;
        }
        covered.push(id);
        let lit = state.render_model().tiles;
        assert!(lit.iter().any(|tile| *tile), "{id} starts with a lit tile");
        let kept = settings(&state);

        let mut state = clear(state);
        let model = state.render_model();
        assert!(model.tiles.iter().all(|tile| !*tile), "{id}");
        assert_eq!(settings(&state), kept, "{id}");
        if let Some(triggers) = model.trigger_types {
            for (tile, lit) in lit.iter().enumerate() {
                let ends = triggers[tile] == TileTriggerType::Deactivate;
                assert_eq!(ends, *lit, "{id} tile {tile}");
            }
        }
        for step in 0..12 {
            let mut context = BehaviorContext::default();
            state = state.on_tick(&mut context);
            let tiles = state.render_model().tiles;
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
