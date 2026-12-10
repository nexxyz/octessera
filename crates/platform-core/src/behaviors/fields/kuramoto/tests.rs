use super::*;

fn context() -> BehaviorContext {
    BehaviorContext::new()
}

fn base() -> KuramotoState {
    KuramotoState::init(serde_json::json!({
        "couplingPct": 0,
        "frequencySpread": 0,
        "jitterPct": 0,
        "phases": [0],
        "frequencies": [4]
    }))
    .unwrap()
}

fn assert_tail_activity(mut state: KuramotoState) {
    let mut context = context();
    let mut consecutive_empty = 0;
    let mut consecutive_full = 0;
    let mut consecutive_same = 0;
    let mut previous = Vec::new();
    for tick in 1..=300 {
        state = KuramotoState::on_tick(state, &mut context);
        let tiles = KuramotoState::render_model(&state).tiles;
        if tick <= 240 {
            previous = tiles;
            continue;
        }
        consecutive_empty = if tiles.iter().all(|tile| !*tile) {
            consecutive_empty + 1
        } else {
            0
        };
        consecutive_full = if tiles.iter().all(|tile| *tile) {
            consecutive_full + 1
        } else {
            0
        };
        consecutive_same = if tiles == previous {
            consecutive_same + 1
        } else {
            0
        };
        assert!(consecutive_empty <= 2, "empty run at tick {tick}");
        assert!(consecutive_full <= 2, "full run at tick {tick}");
        assert!(consecutive_same <= 2, "same-frame run at tick {tick}");
        previous = tiles;
    }
}

#[test]
fn menu_palette_and_normalization_contract() {
    let menu = KuramotoState::config_menu();
    assert_eq!(menu[0].key, "couplingPct");
    assert_eq!(menu[0].max, Some(100));
    assert_eq!(menu[1].key, "frequencySpread");
    assert_eq!(menu[1].max, Some(32));
    assert_eq!(menu[2].key, "jitterPct");
    assert_eq!(menu[2].max, Some(100));
    assert_eq!(menu[3].key, "desyncPulse");

    let state = KuramotoState::restore(serde_json::json!({
        "phases": [999, 2],
        "frequencies": [999],
        "couplingPct": 999,
        "frequencySpread": 999,
        "jitterPct": 999,
        "triggerTypes": ["activate"]
    }))
    .unwrap();
    assert_eq!(state.phases[0], 255);
    assert_eq!(state.frequencies[0], 255);
    assert_eq!(state.coupling_pct, 100);
    assert_eq!(state.frequency_spread, 32);
    assert_eq!(state.jitter_pct, 100);
    assert!(!state.trigger_types.contains(&TileTriggerType::Activate));

    let model = KuramotoState::render_model(&state);
    assert_eq!(model.palette.inactive, crate::palette::BLACK);
    assert_eq!(model.palette.active, [255, 255, 200]);
}

#[test]
fn grid_press_exact_world_tile_activates() {
    let mut context = context();
    let state = base();
    let state = KuramotoState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    assert_eq!(state.phases[grid_index(2, 3)], 255);
    assert_eq!(
        state.trigger_types[grid_index(2, 3)],
        TileTriggerType::Activate
    );
}

#[test]
fn wrap_activates_and_stable_window_does_not_repeat_activate() {
    let mut context = context();
    let mut state = base();
    state.phases[grid_index(1, 1)] = 254;
    state.frequencies[grid_index(1, 1)] = 4;
    let wrapped = KuramotoState::on_tick(state, &mut context);
    assert_eq!(
        wrapped.trigger_types[grid_index(1, 1)],
        TileTriggerType::Activate
    );

    let stable = KuramotoState::on_tick(wrapped, &mut context);
    assert_ne!(
        stable.trigger_types[grid_index(1, 1)],
        TileTriggerType::Activate
    );
}

#[test]
fn a_press_or_desync_between_steps_keeps_a_dark_wraps_deactivate() {
    for input in [
        DeviceInput::GridPress { x: 0, y: 0 },
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "desyncPulse".into(),
        }),
    ] {
        let mut context = context();
        let mut state = base();
        let fast = grid_index(5, 5);
        state.phases[fast] = 250;
        state.frequencies[fast] = 30;
        state = KuramotoState::on_tick(state, &mut context);
        assert_eq!(state.trigger_types[fast], TileTriggerType::Activate);
        state = KuramotoState::on_input(state, input, &mut context);
        state.phases[fast] = 40;
        state = KuramotoState::on_tick(state, &mut context);
        assert_eq!(state.trigger_types[fast], TileTriggerType::Deactivate);
    }
}

#[test]
fn a_flash_deactivates_once_its_tile_is_dark() {
    let mut context = context();
    let mut state = base();
    let slow = grid_index(1, 1);
    let fast = grid_index(5, 5);
    state.phases[slow] = 254;
    state.frequencies[slow] = 4;
    state.phases[fast] = 250;
    state.frequencies[fast] = 30;
    state = KuramotoState::on_tick(state, &mut context);
    assert_eq!(state.trigger_types[slow], TileTriggerType::Activate);
    assert_eq!(state.trigger_types[fast], TileTriggerType::Activate);
    assert!(!KuramotoState::render_model(&state).tiles[fast]);
    state = KuramotoState::on_tick(state, &mut context);
    assert_eq!(state.trigger_types[fast], TileTriggerType::Deactivate);
    let mut slow_triggers = vec![state.trigger_types[slow]];
    while state.phases[slow] <= 12 {
        state = KuramotoState::on_tick(state, &mut context);
        slow_triggers.push(state.trigger_types[slow]);
    }
    assert_eq!(slow_triggers.last(), Some(&TileTriggerType::Deactivate));
    assert!(slow_triggers[..slow_triggers.len() - 1]
        .iter()
        .all(|trigger| *trigger == TileTriggerType::Stable));
}

#[test]
fn desync_changes_phase_without_immediate_activate() {
    let mut context = context();
    let state = base();
    let old = state.phases.clone();
    let state = KuramotoState::on_input(
        state,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "desyncPulse".into(),
        }),
        &mut context,
    );
    assert_ne!(state.phases, old);
    assert!(!state.trigger_types.contains(&TileTriggerType::Activate));
}

#[test]
fn serialization_is_stable_and_skips_triggers() {
    let state = KuramotoState::restore(serde_json::json!({
        "phases": [1, 2, 3],
        "frequencies": [4, 5, 6],
        "triggerTypes": ["activate"]
    }))
    .unwrap();
    let serialized = KuramotoState::save(&state).unwrap();
    assert!(serialized.get("triggerTypes").is_none());
    let restored = KuramotoState::restore(serialized.clone()).unwrap();
    assert_eq!(KuramotoState::save(&restored).unwrap(), serialized);
    assert!(!restored.trigger_types.contains(&TileTriggerType::Activate));
}

#[test]
fn an_older_save_holding_jitter_state_loads_as_it_would_without_it() {
    let saved = serde_json::json!({
        "phases": [1, 2, 3],
        "frequencies": [4, 5, 6],
        "jitterPct": 30
    });
    let mut older = saved.clone();
    older["jitterState"] = serde_json::json!(12345);
    let state = KuramotoState::restore(older).unwrap();
    assert_eq!(state, KuramotoState::restore(saved).unwrap());
    assert!(KuramotoState::save(&state)
        .unwrap()
        .get("jitterState")
        .is_none());
}

#[test]
fn defaults_keep_tail_activity_bounded_through_300_ticks() {
    assert_tail_activity(KuramotoState::init(serde_json::json!({})).unwrap());
}
