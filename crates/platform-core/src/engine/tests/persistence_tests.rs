use super::*;

#[test]
fn captured_persistence_state_preserves_behavior_serialization_and_owns_snapshot() {
    fn assert_send<T: Send>(_: &T) {}

    let make_engine = |behavior, behavior_config| {
        NativeLayerEngine::new(NativeLayerEngineConfig {
            behavior,
            behavior_config,
            interpretation_profile: InterpretationProfile {
                event: InterpretationEventProfile { enabled: true },
                state: InterpretationStateProfile {
                    enabled: true,
                    tick: TickStrategy::WholeGridTransitions,
                },
                x_step: 1,
                y_step: 1,
            },
            ..base_config()
        })
        .unwrap()
    };

    let mut life = make_engine(NativeBehavior::Life, serde_json::json!({ "cells": [] }));
    life.on_input(DeviceInput::GridPress { x: 2, y: 3 })
        .unwrap();
    let expected_life = life.serialized_state().unwrap();
    let life_state = life.state().clone();
    assert_send(&life_state);
    assert_eq!(life_state.serialize().unwrap(), expected_life);

    life.on_input(DeviceInput::GridPress { x: 3, y: 3 })
        .unwrap();
    life.tick().unwrap();
    assert_eq!(life_state.serialize().unwrap(), expected_life);

    let sequencer = make_engine(NativeBehavior::Sequencer, Value::Null);
    let expected_sequencer = sequencer.serialized_state().unwrap();
    let sequencer_state = sequencer.state().clone();
    assert_send(&sequencer_state);
    assert_eq!(sequencer_state.serialize().unwrap(), expected_sequencer);
}
