use super::*;

fn context() -> BehaviorContext {
    BehaviorContext::new()
}

fn base() -> WaveState {
    WaveState::init(serde_json::json!({ "dampingPct": 0, "tensionPct": 50, "impulseStrength": 80 }))
        .unwrap()
}

fn assert_default_extremes_are_single_frame(mut state: WaveState) {
    let mut context = context();
    let mut consecutive_empty = 0;
    let mut consecutive_full = 0;
    for tick in 1..=300 {
        state = WaveState::on_tick(state, &mut context);
        let tiles = WaveState::render_model(&state).tiles;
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
        assert!(consecutive_empty <= 1, "empty run at tick {tick}");
        assert!(consecutive_full <= 1, "full run at tick {tick}");
    }
}

#[test]
fn menu_palette_and_normalization_contract() {
    let menu = WaveState::config_menu();
    assert_eq!(menu[0].key, "dampingPct");
    assert_eq!(menu[0].max, Some(100));
    assert_eq!(menu[1].key, "tensionPct");
    assert_eq!(menu[2].key, "impulseStrength");
    assert_eq!(menu[2].min, Some(1));
    assert_eq!(menu[2].max, Some(127));
    assert_eq!(menu[3].key, "autoImpulseInterval");
    assert_eq!(menu[4].key, "spawnStep");
    assert_eq!(menu[5].key, "dropImpulse");

    let state = WaveState::restore(serde_json::json!({
        "displacement": [999, -999], "velocity": [999],
        "dampingPct": 999, "tensionPct": 999, "impulseStrength": 999,
        "autoImpulseInterval": 999, "spawnStep": 999,
        "triggerTypes": ["activate"]
    }))
    .unwrap();
    assert_eq!(state.displacement[0], CLAMP);
    assert_eq!(state.displacement[1], -CLAMP);
    assert_eq!(state.velocity[0], CLAMP);
    assert_eq!(state.damping_pct, 100);
    assert_eq!(state.tension_pct, 100);
    assert_eq!(state.impulse_strength, 127);
    assert_eq!(state.auto_impulse_interval, 64);
    assert_eq!(state.spawn_step, 63);
    assert_eq!(state.trigger_types[0], TileTriggerType::Stable);

    let model = WaveState::render_model(&state);
    assert_eq!(model.palette.inactive, crate::palette::BLACK);
    assert_eq!(model.palette.active, [180, 240, 255]);
}

#[test]
fn default_auto_impulses_keep_wave_alive_with_bounded_pulses() {
    let mut context = context();
    let mut state = WaveState::init(serde_json::json!({})).unwrap();
    let mut pulse_counts = Vec::new();
    for _ in 0..128 {
        state = WaveState::on_tick(state, &mut context);
        let activates = state
            .trigger_types
            .iter()
            .filter(|trigger| **trigger == TileTriggerType::Activate)
            .count();
        if activates > 0 {
            pulse_counts.push(activates);
        }
    }
    assert!(state.displacement.iter().any(|value| value.abs() >= 12));
    assert!(pulse_counts.len() >= 4);
    // An impulse forces at most 5 tiles; a wave crossing the threshold there adds a few more.
    assert!(pulse_counts.iter().all(|count| *count <= TILE_COUNT / 8));
}

#[test]
fn default_extremes_are_single_frame_through_300_ticks() {
    assert_default_extremes_are_single_frame(WaveState::init(serde_json::json!({})).unwrap());
}

#[test]
fn grid_press_exact_world_tile_activates() {
    let mut context = context();
    let state = base();
    let state = WaveState::on_input(state, DeviceInput::GridPress { x: 2, y: 3 }, &mut context);
    assert_eq!(
        state.displacement[grid_index(2, 3)],
        THRESHOLD + 79 * (CLAMP - THRESHOLD) / 126
    );
    assert_eq!(
        state.trigger_types[grid_index(2, 3)],
        TileTriggerType::Activate
    );
}

#[test]
fn impulse_propagates_and_edges_reflect() {
    let mut context = context();
    let mut state = base();
    state.displacement[grid_index(0, 0)] = 100;
    let ticked = WaveState::on_tick(state, &mut context);
    assert!(ticked.displacement[grid_index(1, 0)] > 0);
    assert!(ticked.displacement[grid_index(0, 1)] > 0);
    assert_eq!(ticked.displacement[grid_index(GRID_WIDTH - 1, 0)], 0);
}

#[test]
fn damping_quiets_and_threshold_deactivates() {
    let mut context = context();
    let mut state =
        WaveState::init(serde_json::json!({ "dampingPct": 100, "tensionPct": 0 })).unwrap();
    state.displacement[0] = THRESHOLD;
    state.velocity[0] = 0;
    state.played = crate::behaviors::native_impl::grid_transitions::PlayedTiles::all_sounding();
    let ticked = WaveState::on_tick(state, &mut context);
    assert!(ticked.displacement[0].abs() < THRESHOLD);
    assert_eq!(ticked.trigger_types[0], TileTriggerType::Deactivate);
}

#[test]
fn drop_impulse_forces_activate_and_serialization_is_stable() {
    let mut context = context();
    let state = base();
    let state = WaveState::on_input(
        state,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "dropImpulse".into(),
        }),
        &mut context,
    );
    assert!(state.trigger_types.contains(&TileTriggerType::Activate));

    let serialized = WaveState::save(&state).unwrap();
    assert!(serialized.get("triggerTypes").is_none());
    let restored = WaveState::restore(serialized.clone()).unwrap();
    assert_eq!(WaveState::save(&restored).unwrap(), serialized);
    assert!(!restored.trigger_types.contains(&TileTriggerType::Activate));
}

#[test]
fn an_impulse_activates_only_the_tiles_it_lifts_past_the_threshold() {
    let mut context = context();
    let mut state = base();
    state.displacement.fill(0);
    state.velocity.fill(0);
    let center = grid_index(GRID_WIDTH / 2, GRID_HEIGHT / 2);
    let state = WaveState::on_input(
        state,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "dropImpulse".into(),
        }),
        &mut context,
    );
    let activated: Vec<_> = (0..TILE_COUNT)
        .filter(|index| state.trigger_types[*index] == TileTriggerType::Activate)
        .collect();
    assert_eq!(activated, [center]);
}

#[test]
fn full_tension_without_damping_stays_in_range() {
    let checker = (0..TILE_COUNT)
        .map(|index| {
            if (index + index / GRID_WIDTH).is_multiple_of(2) {
                CLAMP
            } else {
                -CLAMP
            }
        })
        .collect::<Vec<_>>();
    let mut state = WaveState::init(serde_json::json!({
        "displacement": checker,
        "velocity": checker.iter().map(|value| -value).collect::<Vec<_>>(),
        "dampingPct": 0, "tensionPct": 100, "autoImpulseInterval": 0
    }))
    .unwrap();
    for _ in 0..8 {
        state = WaveState::on_tick(state, &mut context());
        assert!(state.velocity.iter().all(|value| value.abs() <= CLAMP));
        assert!(state.displacement.iter().all(|value| value.abs() <= CLAMP));
    }
}

#[test]
fn interval_4_step_0_impulses_on_steps_0_4_and_8_like_the_other_behaviors() {
    let mut context = context();
    let mut state = WaveState::init(serde_json::json!({
        "displacement": [0], "dampingPct": 100, "autoImpulseInterval": 4, "spawnStep": 0
    }))
    .unwrap();
    let mut impulses = Vec::new();
    for step in 0..12 {
        state = WaveState::on_tick(state, &mut context);
        if state.trigger_types.contains(&TileTriggerType::Activate) {
            impulses.push(step);
        }
    }
    assert_eq!(impulses, [0, 4, 8]);
}

#[test]
fn every_activate_lights_its_tile_and_every_sounding_tile_going_dark_plays_its_off() {
    let mut context = context();
    let mut state = WaveState::init(serde_json::json!({})).unwrap();
    for step in 0..200 {
        let before = WaveState::render_model(&state).tiles;
        let sounding = (0..TILE_COUNT)
            .map(|index| state.played.sounds(index))
            .collect::<Vec<_>>();
        state = if step % 7 == 3 {
            WaveState::on_input(
                state,
                DeviceInput::BehaviorAction(BehaviorActionInput {
                    action_type: "dropImpulse".into(),
                }),
                &mut context,
            )
        } else {
            WaveState::on_tick(state, &mut context)
        };
        let after = WaveState::render_model(&state).tiles;
        for index in 0..TILE_COUNT {
            let trigger = state.trigger_types[index];
            if trigger == TileTriggerType::Activate {
                assert!(after[index], "step {step}: tile {index} activates dark");
            }
            // An input and the step after it play what the input changed as the engine folds it.
            if step % 7 == 3 || step % 7 == 4 {
                continue;
            }
            assert_eq!(
                trigger == TileTriggerType::Deactivate,
                sounding[index] && before[index] && !after[index],
                "step {step}: tile {index} Off disagrees with a sounding tile going dark"
            );
        }
    }
}

#[test]
fn a_wider_swing_plays_louder() {
    let mut displacement = vec![0; TILE_COUNT];
    (displacement[0], displacement[1]) = (20, -100);
    let state = WaveState::restore(serde_json::json!({ "displacement": displacement })).unwrap();
    let model = WaveState::render_model(&state);
    assert_eq!([0, 1].map(|x| model.tile_intensity(x, 0)), [60, 118]);
}
