use super::*;
fn ctx() -> BehaviorContext {
    BehaviorContext::new()
}

#[test]
fn menu_palette_normalize_serialize() {
    let m = FractalExplorerState::config_menu();
    assert_eq!(m[0].key, "zoomRatePct");
    assert_eq!(m[3].key, "fractalMode");
    assert_eq!(m[4].key, "jumpRegion");
    let s=FractalExplorerState::restore(serde_json::json!({"centerX":99999,"zoom":1,"driftX":999,"juliaCx":99999,"fractalMode":"bad","regionIndex":99,"classes":[9],"triggerTypes":["activate"],"iterationLimit":99})).unwrap();
    assert_eq!(s.center_x, 4096);
    assert_eq!(s.zoom, 4);
    assert_eq!(s.drift_x, 64);
    assert_eq!(s.julia_cx, 2048);
    assert_eq!(s.mode, "mandelbrot");
    assert_eq!(s.region_index, 7);
    assert_eq!(s.classes[0], 2);
    assert!(!s.trigger_types.contains(&TileTriggerType::Activate));
    let v = FractalExplorerState::save(&s).unwrap();
    assert!(v.get("triggerTypes").is_none());
    assert!(v.get("tickCounter").is_none());
    assert_eq!(
        FractalExplorerState::save(&FractalExplorerState::restore(v.clone()).unwrap()).unwrap(),
        v
    );
    let model = FractalExplorerState::render_model(&s);
    assert_eq!(model.palette.active, [255, 220, 180]);
}

#[test]
fn default_viewport_has_mixed_mandelbrot_classes() {
    let s = FractalExplorerState::init(serde_json::json!({})).unwrap();
    assert_mixed(&s);
    let start_region = s.region_index;
    let start_zoom = s.zoom;
    let ticked = FractalExplorerState::on_tick(s, &mut ctx());
    assert_eq!(ticked.region_index, start_region);
    assert!(ticked.zoom > start_zoom);
    assert_mixed(&ticked);
}

#[test]
fn default_viewport_remains_mixed_and_evolves_over_many_ticks() {
    let mut c = ctx();
    let mut s = FractalExplorerState::init(serde_json::json!({})).unwrap();
    let mut states = Vec::new();
    for _ in 0..192 {
        s = FractalExplorerState::on_tick(s, &mut c);
        assert_mixed(&s);
        let state = (s.center_x, s.center_y, s.zoom, s.classes.clone());
        if !states.contains(&state) {
            states.push(state);
        }
    }
    assert!(states.len() > 16);
}

#[test]
fn zero_zoom_rate_holds_zoom_while_steering() {
    let mut c = ctx();
    let mut s = FractalExplorerState::init(serde_json::json!({ "zoomRatePct": 0 })).unwrap();
    let zoom = s.zoom;
    for _ in 0..12 {
        s = FractalExplorerState::on_tick(s, &mut c);
        assert_eq!(s.zoom, zoom);
        assert_mixed(&s);
    }
}

#[test]
fn zero_zoom_and_zero_drift_hold_healthy_viewport_steady() {
    let mut c = ctx();
    let mut s = FractalExplorerState::init(serde_json::json!({
        "zoomRatePct": 0,
        "driftPct": 0
    }))
    .unwrap();
    let steady = (s.center_x, s.center_y, s.zoom, s.classes.clone());
    for _ in 0..8 {
        s = FractalExplorerState::on_tick(s, &mut c);
        assert_eq!((s.center_x, s.center_y, s.zoom, s.classes.clone()), steady);
        assert_mixed(&s);
    }
}

#[test]
fn a_press_recenters_on_the_pressed_tile_and_plays_it_only_if_it_lights() {
    let mut c = ctx();
    let mut played_dark = 0;
    let mut played_lit = 0;
    for x in 0..GRID_WIDTH {
        for y in 0..GRID_HEIGHT {
            let s = FractalExplorerState::init(serde_json::json!({})).unwrap();
            let target = (
                s.center_x + tile_offset(x, s.zoom),
                s.center_y + tile_offset(y, s.zoom),
            );
            let pressed =
                FractalExplorerState::on_input(s, DeviceInput::GridPress { x, y }, &mut c);
            assert_eq!((pressed.center_x, pressed.center_y), target);
            let index = grid_index(x, y);
            let lit = pressed.classes[index] != 0;
            if lit {
                played_lit += 1;
                assert_eq!(pressed.trigger_types[index], TileTriggerType::Activate);
            } else {
                played_dark += 1;
                assert_ne!(pressed.trigger_types[index], TileTriggerType::Activate);
            }
            for (i, class) in pressed.classes.iter().enumerate() {
                if pressed.trigger_types[i] == TileTriggerType::Activate {
                    assert_ne!(*class, 0);
                }
            }
        }
    }
    assert!(played_lit > 0 && played_dark > 0);
}

#[test]
fn bad_viewport_recovers_and_bounds_fallback_triggers() {
    let mut c = ctx();
    let s = FractalExplorerState::init(
        serde_json::json!({"centerX":4096,"centerY":4096,"zoom":16000,"zoomRatePct":100}),
    )
    .unwrap();
    let t = FractalExplorerState::on_tick(s, &mut c);
    assert_mixed(&t);
    let activations = t
        .trigger_types
        .iter()
        .filter(|trigger| **trigger == TileTriggerType::Activate)
        .count();
    assert!(activations <= 8);
}

#[test]
fn manual_jump_and_toggle_keep_valid_classes() {
    let mut c = ctx();
    let s = FractalExplorerState::init(serde_json::json!({})).unwrap();
    let jumped = FractalExplorerState::on_input(
        s,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "jumpRegion".into(),
        }),
        &mut c,
    );
    assert_mixed(&jumped);
    let toggled = FractalExplorerState::on_input(
        jumped,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "toggleFractalMode".into(),
        }),
        &mut c,
    );
    assert_eq!(toggled.mode, "julia");
    assert_mixed(&toggled);
    let mut s = toggled;
    for _ in 0..8 {
        s = FractalExplorerState::on_tick(s, &mut c);
        assert_eq!(s.mode, "julia");
        assert_mixed(&s);
    }
}

#[test]
fn drift_bias_breaks_close_ties_without_overwhelming_score() {
    let mut classes = vec![0; TILE_COUNT];
    for y in 0..GRID_HEIGHT {
        for x in 4..GRID_WIDTH {
            classes[grid_index(x, y)] = 2;
        }
    }
    let mut s = FractalExplorerState::init(
        serde_json::json!({ "centerX": -512, "driftX": 3, "driftY": 0 }),
    )
    .unwrap();
    let east = candidate_score(&classes, 1, 0, &s);
    let west = candidate_score(&classes, -1, 0, &s);
    assert!(east > west);
    assert!(east - west <= 2);

    s.drift_pct = 0;
    assert_eq!(
        candidate_score(&classes, 1, 0, &s),
        candidate_score(&classes, -1, 0, &s)
    );
}

#[test]
fn a_dive_past_the_deepest_zoom_starts_over_without_a_trigger_burst() {
    let mut s = FractalExplorerState::init(
        serde_json::json!({ "centerX": -512, "zoom": DEEPEST_ZOOM, "zoomRatePct": 100 }),
    )
    .unwrap();
    s.classes.fill(1);
    let before = s.classes.clone();
    s = FractalExplorerState::on_tick(s, &mut ctx());
    assert!(s.zoom < DEEPEST_ZOOM);
    assert!(s
        .trigger_types
        .iter()
        .all(|trigger| *trigger != TileTriggerType::Activate));
    let darkened: Vec<_> = (0..TILE_COUNT)
        .filter(|i| before[*i] != 0 && s.classes[*i] == 0)
        .collect();
    assert!(!darkened.is_empty());
    assert!(darkened
        .iter()
        .all(|i| s.trigger_types[*i] == TileTriggerType::Deactivate));
}

fn assert_mixed(s: &FractalExplorerState) {
    let visible = s.classes.iter().filter(|class| **class != 0).count();
    assert!((4..=TILE_COUNT - 4).contains(&visible));
    assert!(edge_transitions(&s.classes) > 0);
}

#[test]
fn restore_keeps_the_drift_direction() {
    let mut c = ctx();
    let mut s = FractalExplorerState::init(serde_json::json!({"zoomRatePct": 0})).unwrap();
    for _ in 0..40 {
        s = FractalExplorerState::on_tick(s, &mut c);
    }
    assert_ne!(s.pan, (0, 0));
    let mut restored =
        FractalExplorerState::restore(FractalExplorerState::save(&s).unwrap()).unwrap();
    assert_eq!(restored.pan, s.pan);
    for _ in 0..40 {
        s = FractalExplorerState::on_tick(s, &mut c);
        restored = FractalExplorerState::on_tick(restored, &mut c);
        assert_eq!(
            (s.center_x, s.center_y, s.pan),
            (restored.center_x, restored.center_y, restored.pan)
        );
    }
}

#[test]
fn stores_saved_without_pan_restore_at_rest() {
    let s = FractalExplorerState::restore(serde_json::json!({"pan": [5, "x"]})).unwrap();
    assert_eq!(s.pan, (1, 0));
    assert_eq!(
        FractalExplorerState::restore(serde_json::json!({}))
            .unwrap()
            .pan,
        (0, 0)
    );
}

fn seeded_views(seed: u64) -> Vec<(i32, i32, u16, u8)> {
    crate::behavior_random::LayerRandom::new(Some(seed)).scope(|| {
        let mut s = FractalExplorerState::init(Value::Null).unwrap();
        let mut views = vec![(s.center_x, s.center_y, s.zoom, s.region_index)];
        for _ in 0..4 {
            s = FractalExplorerState::on_input(
                s,
                DeviceInput::BehaviorAction(BehaviorActionInput {
                    action_type: "jumpRegion".into(),
                }),
                &mut ctx(),
            );
            views.push((s.center_x, s.center_y, s.zoom, s.region_index));
        }
        views
    })
}

#[test]
fn the_start_spot_and_jumps_follow_the_seed() {
    assert_eq!(seeded_views(1), seeded_views(1));
    assert!((1..6).any(|seed| seeded_views(seed) != seeded_views(0)));
    let views = seeded_views(2);
    assert!(views.windows(2).all(|pair| pair[0].3 != pair[1].3));
}
