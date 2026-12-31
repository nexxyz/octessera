use platform_core::{
    default_mapping_config, get_native_behavior, list_native_behavior_ids, BehaviorActionInput,
    BehaviorConfigItemType, BehaviorContext, DeviceInput, InterpretationEventProfile,
    InterpretationProfile, InterpretationStateProfile, NativeBehavior, NativeLayerEngine,
    NativeLayerEngineConfig, TickStrategy, GRID_HEIGHT, GRID_WIDTH,
};
use serde_json::Value;

#[test]
fn behavior_actions_and_grid_edges_route_through_public_runtime_contract() {
    let tile_count = GRID_WIDTH * GRID_HEIGHT;
    for id in list_native_behavior_ids() {
        let behavior = get_native_behavior(id).unwrap();
        let base_state = behavior.init(Value::Null).unwrap();
        let menu = base_state.config_menu();

        for item in menu
            .iter()
            .filter(|item| item.item_type == BehaviorConfigItemType::Action)
        {
            let mut context = BehaviorContext::new();
            let state = base_state.clone().on_input(
                DeviceInput::BehaviorAction(BehaviorActionInput {
                    action_type: item.key.clone(),
                }),
                &mut context,
            );
            let ticked = state.on_tick(&mut context);
            assert_eq!(ticked.render_model().tiles.len(), tile_count);
        }

        for (x, y) in [
            (0, 0),
            (GRID_WIDTH - 1, 0),
            (0, GRID_HEIGHT - 1),
            (GRID_WIDTH - 1, GRID_HEIGHT - 1),
            (GRID_WIDTH, 0),
            (0, GRID_HEIGHT),
            (GRID_WIDTH, GRID_HEIGHT),
        ] {
            let mut context = BehaviorContext::new();
            let state = base_state
                .clone()
                .on_input(DeviceInput::GridPress { x, y }, &mut context);
            let model = state.render_model();
            assert_eq!(model.tiles.len(), tile_count);
        }
    }
}

#[test]
fn native_layer_engine_mutators_and_scan_modes_are_publicly_stable() {
    let mut engine = NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior: NativeBehavior::Life,
        behavior_config: Value::Null,
        interpretation_profile: InterpretationProfile {
            event: InterpretationEventProfile { enabled: true },
            state: InterpretationStateProfile {
                enabled: true,
                tick: TickStrategy::WholeGridTransitions,
            },
            x_step: 1,
            y_step: 2,
        },
        mapping_config: default_mapping_config(),
        layer_index: 2,
        random_seed: None,
    })
    .unwrap();

    engine.set_mapping_config(default_mapping_config());
    engine.set_interpretation_profile(platform_core::InterpretationProfile {
        event: InterpretationEventProfile { enabled: true },
        state: platform_core::InterpretationStateProfile {
            enabled: true,
            tick: TickStrategy::WholeGridTransitions,
        },
        x_step: 1,
        y_step: 2,
    });

    let _ = engine
        .on_input(DeviceInput::GridPress { x: 1, y: 1 })
        .unwrap();
    let first = engine.tick().unwrap();
    assert!(!first.events.is_empty());
    assert_eq!(
        engine.model().unwrap().tiles.len(),
        GRID_WIDTH * GRID_HEIGHT
    );
    assert!(matches!(
        engine.state(),
        platform_core::NativeBehaviorState::Life(_)
    ));

    engine.reset_transport_phase();
    let second = engine.tick().unwrap();
    assert_eq!(second.model.tiles.len(), GRID_WIDTH * GRID_HEIGHT);
}
