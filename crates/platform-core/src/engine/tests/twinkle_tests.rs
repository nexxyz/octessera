use super::*;

fn twinkle_engine() -> NativeLayerEngine {
    let mut tiles = vec![false; GRID_WIDTH * GRID_HEIGHT];
    tiles[0] = true;
    NativeLayerEngine::new(NativeLayerEngineConfig {
        behavior: NativeBehavior::Twinkle,
        behavior_config: serde_json::json!({
            "tiles": tiles,
            "ages": [0],
            "density": 1,
            "birthChancePct": 100,
            "fadeChancePct": 100,
            "starLife": 1,
            "clusterBiasPct": 0,
            "seed": 19
        }),
        interpretation_profile: InterpretationProfile {
            id: "twinkle_events".into(),
            event: InterpretationEventProfile { enabled: true },
            state: InterpretationStateProfile {
                enabled: false,
                tick: TickStrategy::WholeGridTransitions,
            },
            x: AxisStrategy::ScaleStep { step: 1 },
            y: AxisStrategy::ScaleStep { step: 2 },
        },
        ..base_config()
    })
    .unwrap()
}

#[test]
fn auto_death_birth_then_cap_press_has_only_fresh_events() {
    let mut engine = twinkle_engine();
    let tick = engine.tick(120.0).unwrap();
    let tick_intents = tick
        .event_intents
        .iter()
        .filter_map(Option::as_ref)
        .collect::<Vec<_>>();
    assert_eq!(tick_intents.len(), 2);
    assert!(tick_intents
        .iter()
        .any(|intent| intent.kind == TileTriggerKind::Deactivate));
    assert!(tick_intents
        .iter()
        .any(|intent| intent.kind == TileTriggerKind::Activate));

    let model = engine.model().unwrap();
    let replacement_target = model
        .tiles
        .iter()
        .enumerate()
        .position(|(_, active)| !*active)
        .unwrap();
    let existing_star = model
        .tiles
        .iter()
        .enumerate()
        .position(|(_, active)| *active)
        .unwrap();
    let input = engine
        .on_input_with_events(
            DeviceInput::GridPress {
                x: replacement_target % GRID_WIDTH,
                y: replacement_target / GRID_WIDTH,
            },
            120.0,
        )
        .unwrap();
    assert_eq!(
        input
            .live_tiles
            .iter()
            .map(|intent| (intent.x, intent.y, intent.kind))
            .collect::<Vec<_>>(),
        [(
            replacement_target % GRID_WIDTH,
            replacement_target / GRID_WIDTH,
            TileTriggerKind::Activate
        )],
        "the press plays its own tile live"
    );
    let step_intents = engine
        .tick(120.0)
        .unwrap()
        .event_intents
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
    assert!(
        step_intents.iter().any(|intent| {
            intent.x == existing_star % GRID_WIDTH
                && intent.y == existing_star / GRID_WIDTH
                && intent.kind == TileTriggerKind::Deactivate
        }),
        "the star it put out ends at the next step: {step_intents:?}"
    );
    assert!(!step_intents.iter().any(|intent| {
        intent.x == replacement_target % GRID_WIDTH
            && intent.y == replacement_target / GRID_WIDTH
            && intent.kind == TileTriggerKind::Activate
    }));
}

#[test]
fn transport_reset_preserves_twinkle_rng_and_world_state() {
    let mut engine = twinkle_engine();
    engine.tick(120.0).unwrap();
    let before = engine.state().clone();

    engine.reset_transport_phase();

    assert_eq!(engine.state(), &before);
    let NativeBehaviorState::Twinkle(state) = engine.state() else {
        panic!("expected twinkle state");
    };
    assert!(state.rng_counter > 0);
}
