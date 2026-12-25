use super::*;

fn ctx() -> BehaviorContext {
    BehaviorContext::new()
}

#[test]
fn menu_palette_normalize_serialize() {
    let m = InkState::config_menu();
    assert_eq!(m[0].key, "diffusionPct");
    assert_eq!(m[0].max, Some(100));
    assert_eq!(m[2].key, "dropStrength");
    assert_eq!(m[2].max, Some(255));
    assert_eq!(m[3].key, "autoDropInterval");
    assert_eq!(m[4].key, "spawnStep");
    assert_eq!(m[5].key, "dropInk");
    assert_eq!(m[6].key, "clearInk");
    let s = InkState::restore(serde_json::json!({"ink":[999,7],"diffusionPct":999,"fadePct":999,"dropStrength":999,"autoDropInterval":999,"spawnStep":999,"tickCounter":9,"triggerTypes":["activate"]})).unwrap();
    assert_eq!(s.ink[0], 255);
    assert_eq!(s.diffusion_pct, 100);
    assert_eq!(s.fade_pct, 100);
    assert_eq!(s.drop_strength, 255);
    assert_eq!(s.auto_drop_interval, 64);
    assert_eq!(s.spawn_step, 63);
    assert_eq!(s.tick_counter, 0);
    assert!(!s.trigger_types.contains(&TileTriggerType::Activate));
    let v = InkState::save(&s).unwrap();
    assert!(v.get("triggerTypes").is_none());
    assert!(v.get("tickCounter").is_none());
    assert_eq!(
        InkState::save(&InkState::restore(v.clone()).unwrap()).unwrap(),
        v
    );
    let model = InkState::render_model(&s);
    assert_eq!(model.palette.active, [120, 80, 255]);
    assert_eq!(model.palette.inactive, crate::palette::BLACK);
}

#[test]
fn default_autodrops_keep_ink_alive_with_bounded_pulses() {
    let mut c = ctx();
    let mut s = InkState::init(serde_json::json!({})).unwrap();
    let mut pulse_counts = Vec::new();
    for _ in 0..128 {
        s = InkState::on_tick(s, &mut c);
        let activates = s
            .trigger_types
            .iter()
            .filter(|trigger| **trigger == TileTriggerType::Activate)
            .count();
        if activates > 0 {
            pulse_counts.push(activates);
        }
    }
    assert!(s.ink.iter().filter(|value| **value >= VISIBLE).count() > 0);
    assert!(pulse_counts.len() >= 4);
    assert!(pulse_counts.iter().all(|count| *count <= 5));
}

#[test]
fn grid_press_force_activate_and_clear_deactivates() {
    let mut c = ctx();
    let s = InkState::init(serde_json::json!({"dropStrength":20})).unwrap();
    let s = InkState::on_input(s, DeviceInput::GridPress { x: 2, y: 3 }, &mut c);
    assert_eq!(s.ink[grid_index(2, 3)], drop_amount(&s));
    assert_eq!(
        u16::from(drop_amount(&s)),
        u16::from(VISIBLE) + 19 * u16::from(255 - VISIBLE) / 254
    );
    assert_eq!(s.trigger_types[grid_index(2, 3)], TileTriggerType::Activate);
    let cleared = InkState::on_input(
        s,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "clearInk".into(),
        }),
        &mut c,
    );
    assert_eq!(cleared.ink[grid_index(2, 3)], 0);
    assert_eq!(
        cleared.trigger_types[grid_index(2, 3)],
        TileTriggerType::Deactivate
    );
}

#[test]
fn diffusion_fade_thresholds_and_edges() {
    let mut c = ctx();
    let mut s = InkState::init(serde_json::json!({"diffusionPct":100,"fadePct":0})).unwrap();
    s.ink[grid_index(1, 0)] = 255;
    let t = InkState::on_tick(s, &mut c);
    assert!(t.ink[grid_index(0, 0)] > 0);
    assert_eq!(t.ink[grid_index(GRID_WIDTH - 1, 0)], 0);
    let mut s = InkState::init(serde_json::json!({"diffusionPct":0,"fadePct":100})).unwrap();
    s.ink[0] = VISIBLE;
    s.played = crate::behaviors::native_impl::grid_transitions::PlayedTiles::all_sounding();
    let t = InkState::on_tick(s, &mut c);
    assert_eq!(t.trigger_types[0], TileTriggerType::Deactivate);
    let mut s = InkState::init(serde_json::json!({"diffusionPct":0,"fadePct":0})).unwrap();
    s.ink[0] = ACTIVATE - 1;
    let pressed = InkState::on_input(s, DeviceInput::GridPress { x: 0, y: 0 }, &mut c);
    assert_eq!(pressed.trigger_types[0], TileTriggerType::Activate);
}

#[test]
fn drop_ink_splash_forces_activate() {
    let mut c = ctx();
    let s = InkState::init(serde_json::json!({"dropStrength":40})).unwrap();
    let s = InkState::on_input(
        s,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "dropInk".into(),
        }),
        &mut c,
    );
    assert_eq!(
        s.trigger_types[grid_index(GRID_WIDTH / 2, GRID_HEIGHT / 2)],
        TileTriggerType::Activate
    );
    assert!(s.trigger_types.contains(&TileTriggerType::Activate));

    let s = InkState::init(serde_json::json!({"dropStrength":1})).unwrap();
    let s = InkState::on_input(
        s,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "dropInk".into(),
        }),
        &mut c,
    );
    assert_eq!(
        s.trigger_types
            .iter()
            .filter(|trigger| **trigger == TileTriggerType::Activate)
            .count(),
        1
    );
}

#[test]
fn scheduled_drops_land_on_random_tiles() {
    crate::behavior_random::LayerRandom::new(Some(7)).scope(|| {
        let mut context = ctx();
        let config =
            serde_json::json!({ "diffusionPct": 0, "fadePct": 100, "autoDropInterval": 1 });
        let mut state = InkState::init(config).unwrap();
        let mut dropped = [false; TILE_COUNT];
        for _ in 0..64 {
            state = InkState::on_tick(state, &mut context);
            for (tile, trigger) in state.trigger_types.iter().enumerate() {
                dropped[tile] |= *trigger == TileTriggerType::Activate;
            }
        }
        assert!(dropped.iter().filter(|tile| **tile).count() > 32);
    });
}

#[test]
fn interval_4_step_0_drops_on_steps_0_4_and_8_like_the_other_behaviors() {
    let mut context = ctx();
    let config = serde_json::json!({
        "diffusionPct": 0, "fadePct": 100, "autoDropInterval": 4, "spawnStep": 0
    });
    let mut state = InkState::init(config).unwrap();
    let mut drops = Vec::new();
    for step in 0..12 {
        state = InkState::on_tick(state, &mut context);
        if state.trigger_types.contains(&TileTriggerType::Activate) {
            drops.push(step);
        }
    }
    assert_eq!(drops, [0, 4, 8]);
}

#[test]
fn more_ink_plays_louder() {
    let mut ink = vec![0; TILE_COUNT];
    (ink[0], ink[1]) = (20, 180);
    let state = InkState::restore(serde_json::json!({ "ink": ink })).unwrap();
    let model = InkState::render_model(&state);
    assert_eq!([0, 1].map(|x| model.tile_intensity(x, 0)), [53, 119]);
}
