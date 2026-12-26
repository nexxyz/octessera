use super::*;

#[test]
fn pulse_expands_lifespans_and_wavefront_only_adds_leading_edge() {
    let mut context = BehaviorContext::new();
    let state = ShapesState::init(
        serde_json::json!({ "pulseShape": "diamond", "lifespan": 2, "maxRadius": 4, "autoPulseInterval": 0 }),
    )
    .unwrap();
    let state = ShapesState::on_input(state, DeviceInput::GridPress { x: 3, y: 3 }, &mut context);
    assert_eq!(state.pulses[0].radius, 0);
    assert!(state.lifetimes[grid_index(3, 3)] > 0);

    let ticked = ShapesState::on_tick(state, &mut context);
    assert_eq!(ticked.pulses[0].radius, 1);
    assert!(ticked.lifetimes[grid_index(4, 3)] > 0);

    let mut ticked = ticked;
    for radius in 2..=4 {
        ticked = ShapesState::on_tick(ticked, &mut context);
        assert_eq!(ticked.pulses[0].radius, radius);
    }
    let expired = ShapesState::on_tick(ticked, &mut context);
    assert!(expired.pulses.is_empty());
}

#[test]
fn shapes_render_and_config_menu_match_contract() {
    let state = ShapesState::init(Value::Null).unwrap();
    let model = ShapesState::render_model(&state);
    assert_eq!(model.trigger_types.as_ref().unwrap().len(), TILE_COUNT);
    assert_eq!(
        ShapesState::config_menu()
            .iter()
            .map(|item| item.key.as_str())
            .collect::<Vec<_>>(),
        vec![
            "pulseShape",
            "lifespan",
            "maxRadius",
            "autoPulseInterval",
            "spawnStep",
            "spawnPulse",
            "clearGrid"
        ]
    );
}

#[test]
fn a_shape_no_option_names_loads_as_ring() {
    for (saved, loaded) in [("bogus", "ring"), ("", "ring"), ("cross", "cross")] {
        let state = ShapesState::init(serde_json::json!({ "pulseShape": saved })).unwrap();
        assert_eq!(state.pulse_shape, loaded, "{saved}");
    }
}

#[test]
fn default_avoids_consecutive_empty_or_full_frames() {
    let mut context = BehaviorContext::new();
    let mut state = ShapesState::init(Value::Null).unwrap();
    let mut empty_run = 0usize;
    let mut full_run = 0usize;
    for _ in 0..300 {
        state = ShapesState::on_tick(state, &mut context);
        let tiles = ShapesState::render_model(&state).tiles;
        let visible = tiles.iter().filter(|tile| **tile).count();
        empty_run = if visible == 0 { empty_run + 1 } else { 0 };
        full_run = if visible == TILE_COUNT {
            full_run + 1
        } else {
            0
        };
        assert!(empty_run <= 1);
        assert!(full_run <= 1);
        assert!(
            state
                .trigger_types
                .iter()
                .filter(|trigger| **trigger == TileTriggerType::Activate)
                .count()
                <= TILE_COUNT / 2
        );
    }
}

#[test]
fn a_filled_shape_lights_its_whole_disk_while_it_grows() {
    let mut context = BehaviorContext::new();
    let config = serde_json::json!({ "lifespan": 1, "maxRadius": 4, "autoPulseInterval": 0 });
    for (shape, center_lit) in [("filled", true), ("ring", false)] {
        let mut config = config.clone();
        config["pulseShape"] = shape.into();
        let mut state = ShapesState::init(config).unwrap();
        for _ in 0..2 {
            state = ShapesState::on_tick(state, &mut context);
        }
        assert_eq!(state.pulses[0].radius, 2);
        assert_eq!(state.lifetimes[grid_index(4, 4)] > 0, center_lit, "{shape}");
        assert!(state.lifetimes[grid_index(6, 4)] > 0, "{shape}");
    }
}

#[test]
fn a_loaded_max_radius_is_held_to_4_through_12() {
    for (loaded, held) in [(2, 4), (32, 12)] {
        let state = ShapesState::init(serde_json::json!({ "maxRadius": loaded })).unwrap();
        assert_eq!((state.max_radius, state.pulses[0].max_radius), (held, held));
        let mut saved = serde_json::to_value(&state).unwrap();
        saved["maxRadius"] = loaded.into();
        saved["pulses"][0]["maxRadius"] = loaded.into();
        let state = ShapesState::restore(saved).unwrap();
        assert_eq!((state.max_radius, state.pulses[0].max_radius), (held, held));
    }
}

#[test]
fn a_hand_edited_huge_pulse_loads_on_the_grid_and_steps_without_overflow() {
    let state = ShapesState::init(serde_json::json!({})).unwrap();
    let mut saved = serde_json::to_value(&state).unwrap();
    saved["pulses"][0]["ox"] = usize::MAX.into();
    saved["pulses"][0]["oy"] = usize::MAX.into();
    saved["pulses"][0]["radius"] = usize::MAX.into();
    let state = ShapesState::restore(saved).unwrap();
    let pulse = &state.pulses[0];
    assert_eq!((pulse.ox, pulse.oy), (GRID_WIDTH - 1, GRID_HEIGHT - 1));
    assert_eq!(pulse.radius, pulse.max_radius);
    let ticked = ShapesState::on_tick(state, &mut BehaviorContext::new());
    assert!(ticked
        .pulses
        .iter()
        .all(|pulse| pulse.radius <= pulse.max_radius));
}

#[test]
fn spawn_pulse_starts_on_a_dark_tile_and_plays_it() {
    let mut context = BehaviorContext::new();
    let mut state = ShapesState::init(Value::Null).unwrap();
    state.lifetimes.fill(5);
    let open = grid_index(6, 1);
    state.lifetimes[open] = 0;
    let spawned = ShapesState::on_input(
        state,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "spawnPulse".into(),
        }),
        &mut context,
    );
    let pulse = spawned.pulses.last().unwrap();
    assert_eq!(grid_index(pulse.ox, pulse.oy), open);
    assert_eq!(spawned.trigger_types[open], TileTriggerType::Activate);
}
