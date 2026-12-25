use super::*;
fn ctx() -> BehaviorContext {
    BehaviorContext::new()
}

#[test]
fn menu_palette_normalize_serialize() {
    let m = CracksState::config_menu();
    assert_eq!(m[0].key, "stressPct");
    assert_eq!(m[3].key, "shatterThreshold");
    assert_eq!(m[4].key, "impact");
    assert_eq!(m[5].key, "replacePane");
    let s=CracksState::restore(serde_json::json!({"tiles":[9],"stress":[999],"pendingShatter":true,"stressPct":999,"branchPct":999,"propagationPct":999,"shatterThreshold":99,"triggerTypes":["activate"]})).unwrap();
    assert_eq!(s.tiles[0], TIP);
    assert_eq!(s.stress[0], 255);
    assert!(s.pending_shatter);
    assert_eq!(s.stress_pct, 100);
    assert_eq!(s.shatter_threshold, 64);
    assert!(!s.trigger_types.contains(&TileTriggerType::Activate));
    let v = CracksState::save(&s).unwrap();
    assert!(v.get("triggerTypes").is_none());
    assert!(v.get("tickCounter").is_none());
    assert_eq!(
        CracksState::save(&CracksState::restore(v.clone()).unwrap()).unwrap(),
        v
    );
    let model = CracksState::render_model(&s);
    assert_eq!(model.palette.active, [255, 245, 210]);

    let malformed = CracksState::restore(serde_json::json!({
        "tiles": [2], "stressPct": 77, "pendingShatter": "yes please"
    }))
    .unwrap();
    assert_eq!(malformed.tiles[0], CRACK);
    assert_eq!(malformed.stress_pct, 77);
    assert!(!malformed.pending_shatter);
}

#[test]
fn impact_and_replace_triggers() {
    let mut c = ctx();
    let s = CracksState::init(serde_json::json!({})).unwrap();
    let s = CracksState::on_input(s, DeviceInput::GridPress { x: 2, y: 3 }, &mut c);
    assert_eq!(s.tiles[grid_index(2, 3)], TIP);
    assert_eq!(s.trigger_types[grid_index(2, 3)], TileTriggerType::Activate);
    let r = CracksState::on_input(
        s,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "replacePane".into(),
        }),
        &mut c,
    );
    assert_eq!(r.tiles[grid_index(2, 3)], CLEAR);
    assert_eq!(
        r.trigger_types[grid_index(2, 3)],
        TileTriggerType::Deactivate
    );
}

#[test]
fn propagation_branch_no_wrap_and_stress_stable() {
    let mut c = ctx();
    let mut s = CracksState::restore(
        serde_json::json!({"propagationPct":100,"branchPct":100,"stressPct":0}),
    )
    .unwrap();
    s.tiles[grid_index(0, 0)] = TIP;
    s.stress[grid_index(0, 1)] = 200;
    s.stress[grid_index(1, 0)] = 100;
    let t = CracksState::on_tick(s, &mut c);
    assert_eq!(t.tiles[grid_index(0, 0)], CRACK);
    assert_eq!(t.tiles[grid_index(0, 1)], TIP);
    assert_ne!(t.tiles[grid_index(GRID_WIDTH - 1, 0)], TIP);
    assert!(t.tiles.iter().filter(|v| **v == TIP).count() >= 1);
    let mut s =
        CracksState::restore(serde_json::json!({"propagationPct":100,"branchPct":0,"stressPct":0}))
            .unwrap();
    s.tiles[grid_index(3, 3)] = TIP;
    s.stress[grid_index(3, 4)] = 100;
    s.stress[grid_index(4, 3)] = 100;
    let t = CracksState::on_tick(s, &mut c);
    assert_eq!(t.tiles[grid_index(3, 4)], TIP);
    assert_ne!(t.tiles[grid_index(4, 3)], TIP);

    let mut s =
        CracksState::restore(serde_json::json!({"stressPct":0, "propagationPct":0})).unwrap();
    s.tiles[grid_index(7, 7)] = TIP;
    s.tiles[0] = STRESS;
    s.stress[0] = STRESS_VISIBLE;
    let t = CracksState::on_tick(s, &mut c);
    assert_eq!(t.trigger_types[0], TileTriggerType::Stable);
}

#[test]
fn a_crack_across_the_pane_shatters_it_from_three_quarters_of_the_threshold() {
    let mut c = ctx();
    let config = serde_json::json!({ "shatterThreshold": 10, "stressPct": 0, "propagationPct": 0 });
    let mut disconnected = CracksState::init(config.clone()).unwrap();
    for x in 0..4 {
        disconnected.tiles[grid_index(x, 0)] = CRACK;
        disconnected.tiles[grid_index(x + 4, 7)] = CRACK;
    }
    let disconnected = CracksState::on_tick(disconnected, &mut c);
    assert!(!disconnected.pending_shatter);

    let mut connected = CracksState::init(config).unwrap();
    for y in 0..GRID_HEIGHT {
        connected.tiles[grid_index(2, y)] = CRACK;
    }
    let connected = CracksState::on_tick(connected, &mut c);
    assert!(connected.pending_shatter);

    let mut short = CracksState::init(serde_json::json!({
        "shatterThreshold": 64, "stressPct": 0, "propagationPct": 0
    }))
    .unwrap();
    for y in 0..GRID_HEIGHT {
        short.tiles[grid_index(2, y)] = CRACK;
    }
    assert!(!CracksState::on_tick(short, &mut c).pending_shatter);
}

#[test]
fn shatter_pending_then_replacement() {
    let mut c = ctx();
    let mut s = CracksState::init(serde_json::json!({"shatterThreshold":1})).unwrap();
    s.tiles[0] = TIP;
    let t = CracksState::on_tick(s, &mut c);
    assert!(t.pending_shatter);
    let dissolving = CracksState::on_tick(t, &mut c);
    assert!(dissolving.tiles.iter().filter(|v| **v != CLEAR).count() < TILE_COUNT);
    assert!(dissolving.pending_shatter);
}

#[test]
fn default_tail_stays_bounded_and_non_terminal() {
    let mut c = ctx();
    let mut s = CracksState::init(serde_json::json!({})).unwrap();
    let mut same = 0;
    let mut terminal = 0;
    let mut previous = visible_tiles(&s.tiles, &s.stress);
    for _ in 0..300 {
        s = CracksState::on_tick(s, &mut c);
        let visible = visible_tiles(&s.tiles, &s.stress);
        let activates = s.trigger_types.contains(&TileTriggerType::Activate);
        same = if visible == previous && !activates {
            same + 1
        } else {
            0
        };
        terminal = if visible.iter().all(|v| *v) || visible.iter().all(|v| !*v) {
            terminal + 1
        } else {
            0
        };
        assert!(same <= 2);
        assert!(terminal <= 2);
        let bursts = s
            .trigger_types
            .iter()
            .filter(|trigger| {
                matches!(
                    trigger,
                    TileTriggerType::Activate | TileTriggerType::Deactivate
                )
            })
            .count();
        assert!(bursts <= 24);
        previous = visible;
    }
}

#[test]
fn stress_accumulates_decays_and_an_untipped_pane_takes_the_next_impact_on_unbroken_glass() {
    let mut c = ctx();
    let s = CracksState::restore(serde_json::json!({
        "tiles": [0], "stress": [0], "stressPct": 100,
        "propagationPct": 0, "branchPct": 0, "shatterThreshold": 64
    }))
    .unwrap();
    let t = CracksState::on_tick(s, &mut c);
    assert_eq!(t.stress[0], 96);
    assert_eq!(t.tiles[0], TIP);

    let mut stressed = CracksState::init(serde_json::json!({
        "tiles": vec![STRESS; TILE_COUNT],
        "stress": vec![STRESS_VISIBLE; TILE_COUNT],
        "stressPct": 0,
        "propagationPct": 0
    }))
    .unwrap();
    stressed.tick_counter = 0;
    let decayed = CracksState::on_tick(stressed, &mut c);
    let decayed_index = decayed
        .stress
        .iter()
        .position(|stress| *stress == STRESS_VISIBLE - 16)
        .unwrap();
    assert_eq!(decayed.tiles[decayed_index], CLEAR);
    assert_eq!(
        decayed.trigger_types[decayed_index],
        TileTriggerType::Deactivate
    );

    let mut static_state = CracksState::restore(serde_json::json!({
        "stressPct": 100, "propagationPct": 0
    }))
    .unwrap();
    static_state.tiles.fill(CLEAR);
    static_state.stress.fill(0);
    let struck = CracksState::on_tick(static_state.clone(), &mut c);
    assert_eq!(struck.tiles[0], TIP);
    assert_eq!(struck.stress[0], 96);
    static_state.tiles[0] = CRACK;
    let struck = CracksState::on_tick(static_state, &mut c);
    assert_eq!(struck.tiles[0], CRACK);
    assert_eq!(struck.tiles[1], TIP);
    assert_eq!(struck.trigger_types[1], TileTriggerType::Activate);
}

#[test]
fn pending_shatter_dissolves_to_new_impact_and_replace_clears_flag_state() {
    let mut c = ctx();
    let mut s =
        CracksState::init(serde_json::json!({"pendingShatter": true, "stressPct": 0})).unwrap();
    s.tiles.fill(CLEAR);
    s.stress.fill(0);
    s.tiles[grid_index(1, 1)] = CRACK;
    s.stress[grid_index(2, 2)] = STRESS_VISIBLE;
    for _ in 0..20 {
        s = CracksState::on_tick(s, &mut c);
        if !s.pending_shatter {
            break;
        }
    }
    assert!(!s.pending_shatter);
    assert_eq!(s.tiles[grid_index(GRID_WIDTH / 2, GRID_HEIGHT / 2)], TIP);

    let replaced = CracksState::on_input(
        s,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "replacePane".into(),
        }),
        &mut c,
    );
    assert!(replaced.tiles.iter().all(|tile| *tile == CLEAR));
    assert!(replaced.stress.iter().all(|stress| *stress == 0));
}

#[test]
fn threshold_and_blocked_tip_semantics() {
    let mut c = ctx();
    let mut threshold = CracksState::init(serde_json::json!({
        "shatterThreshold": 3, "stressPct": 0, "propagationPct": 0
    }))
    .unwrap();
    threshold.tiles[0] = CRACK;
    threshold.tiles[1] = CRACK;
    threshold.tiles[2] = TIP;
    assert!(CracksState::on_tick(threshold, &mut c).pending_shatter);

    let mut blocked = CracksState::init(serde_json::json!({
        "stressPct": 0, "propagationPct": 100, "branchPct": 100, "shatterThreshold": 64
    }))
    .unwrap();
    blocked.tiles.fill(CRACK);
    blocked.tiles[grid_index(3, 3)] = TIP;
    let ticked = CracksState::on_tick(blocked, &mut c);
    assert_eq!(ticked.tiles[grid_index(3, 3)], CRACK);
    assert!(!ticked.tiles.contains(&TIP));
}

// A tip moves or retires every tick; only a shatter's dissolve (a few ticks) is quiet before the
// next impact, so a default pane never goes longer than this without an Activate.
const SHATTER_AND_REIMPACT_TICKS: usize = 8;

#[test]
fn default_pane_keeps_activating_across_salts() {
    for salt in 0..200u64 {
        let mut random = crate::behavior_random::LayerRandom::new(Some(salt));
        random.scope(|| {
            let mut c = ctx();
            let mut s = CracksState::init(serde_json::json!({})).unwrap();
            let mut last_activate = 0;
            for tick in 1..=3000 {
                s = CracksState::on_tick(s, &mut c);
                if s.trigger_types.contains(&TileTriggerType::Activate) {
                    last_activate = tick;
                }
                assert!(
                    tick - last_activate <= SHATTER_AND_REIMPACT_TICKS,
                    "salt {salt}: no activate between ticks {last_activate} and {tick}"
                );
            }
        });
    }
}

#[test]
fn slow_propagation_still_shatters_and_low_stress_still_shows_haze() {
    crate::behavior_random::LayerRandom::new(Some(7)).scope(|| {
        let mut c = ctx();
        let mut s = CracksState::init(serde_json::json!({ "propagationPct": 0 })).unwrap();
        let mut shatters = 0;
        for _ in 0..600 {
            let pending = s.pending_shatter;
            s = CracksState::on_tick(s, &mut c);
            shatters += usize::from(!pending && s.pending_shatter);
        }
        assert!(shatters >= 2, "{shatters}");
        for stress in [1, 5, 15] {
            let config = serde_json::json!({ "stressPct": stress, "propagationPct": 0 });
            let mut s = CracksState::init(config).unwrap();
            let mut haze = 0;
            for _ in 0..600 {
                s = CracksState::on_tick(s, &mut c);
                haze = haze.max(s.tiles.iter().filter(|tile| **tile == STRESS).count());
            }
            assert!(haze > 0, "stress {stress}");
        }
    });
}

#[test]
fn a_restored_hazy_tile_without_stress_ticks_safely() {
    let mut c = ctx();
    let restored =
        CracksState::restore(serde_json::json!({ "tiles": vec![STRESS; TILE_COUNT] })).unwrap();
    let ticked = CracksState::on_tick(restored, &mut c);
    assert!(ticked.tiles.iter().filter(|tile| **tile == TIP).count() <= 1);
}

#[test]
fn a_pane_built_from_edited_settings_starts_from_the_center_impact() {
    let fresh = CracksState::init(Value::Null).unwrap();
    let edited = CracksState::init(serde_json::json!({ "branchPct": 40 })).unwrap();
    assert_eq!(edited.tiles, fresh.tiles);
    assert_eq!(edited.tiles[grid_index(0, 0)], CLEAR);
}

#[test]
fn a_tile_that_breaks_under_more_stress_plays_louder() {
    let played = [10, 60, 120].map(|stress| {
        let pane = serde_json::json!({
            "tiles": [TIP], "stress": [0, stress], "stressPct": 0, "branchPct": 0,
        });
        let state = CracksState::restore(pane).unwrap();
        let state = CracksState::on_tick(state, &mut BehaviorContext::new());
        CracksState::render_model(&state).tile_intensity(1, 0)
    });
    assert_eq!(played, [77, 98, 124]);
}

#[test]
fn a_new_pane_plays_its_first_crack_by_its_own_stress() {
    let center = grid_index(GRID_WIDTH / 2, GRID_HEIGHT / 2);
    let mut stress = vec![0; TILE_COUNT];
    stress[center] = 255;
    let pane = serde_json::json!({ "tiles": vec![CRACK; TILE_COUNT], "stress": stress, "pendingShatter": true });
    let mut state = CracksState::restore(pane).unwrap();
    while state.pending_shatter {
        state = CracksState::on_tick(state, &mut BehaviorContext::new());
    }
    let model = CracksState::render_model(&state);
    assert_eq!(model.tile_intensity(GRID_WIDTH / 2, GRID_HEIGHT / 2), 113);
}
