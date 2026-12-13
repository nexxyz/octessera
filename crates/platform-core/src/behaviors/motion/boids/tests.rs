use super::*;

fn ctx() -> BehaviorContext {
    BehaviorContext::new()
}

#[test]
fn menu_palette_normalize_serialize() {
    let m = BoidsState::config_menu();
    assert_eq!(m[0].key, "flockSize");
    assert_eq!(m[0].max, Some(24));
    assert_eq!(m[4].key, "scatterFlock");
    assert_eq!(m[5].key, "seedFlock");
    let s=BoidsState::restore(serde_json::json!({"x":[999],"y":[-9],"vx":[99],"vy":[-99],"activeCount":99,"separationPct":999,"alignmentPct":999,"cohesionPct":999,"tickCounter":7,"triggerTypes":["activate"]})).unwrap();
    assert_eq!(s.x.len(), MAX_BOIDS);
    assert_eq!(s.x[0], WORLD_MAX_X);
    assert_eq!(s.y[0], 0);
    assert_eq!(s.vx[0], SPEED);
    assert_eq!(s.vy[0], -SPEED);
    assert_eq!(s.active_count, MAX_BOIDS);
    assert_eq!(s.tick_counter, 0);
    assert!(!s.trigger_types.contains(&TileTriggerType::Activate));
    let v = BoidsState::save(&s).unwrap();
    assert!(v.get("triggerTypes").is_none());
    assert!(v.get("tickCounter").is_none());
    assert_eq!(
        BoidsState::save(&BoidsState::restore(v.clone()).unwrap()).unwrap(),
        v
    );
    let model = BoidsState::render_model(&s);
    assert_eq!(model.palette.active, [255, 240, 160]);
    assert_eq!(model.palette.inactive, crate::palette::BLACK);
}

#[test]
fn grid_press_world_space_and_max_replacement() {
    let mut c = ctx();
    let mut s = BoidsState::init(serde_json::json!({"flockSize":24})).unwrap();
    s = BoidsState::on_input(s, DeviceInput::GridPress { x: 2, y: 3 }, &mut c);
    assert!(s
        .x
        .iter()
        .zip(s.y.iter())
        .take(s.active_count)
        .any(|(x, y)| *x == 32 && *y == 48));
    assert_eq!(s.trigger_types[grid_index(2, 3)], TileTriggerType::Activate);

    let occupied = BoidsState::on_input(s, DeviceInput::GridPress { x: 2, y: 3 }, &mut c);
    assert_eq!(
        occupied.trigger_types[grid_index(2, 3)],
        TileTriggerType::Activate
    );
}

#[test]
fn tick_reflects_socially_changes_and_trigger_contract() {
    let mut c = ctx();
    let s=BoidsState::init(serde_json::json!({"flockSize":2,"x":[0,16],"y":[0,0],"vx":[-12,0],"vy":[0,0],"separationPct":100,"alignmentPct":100,"cohesionPct":100})).unwrap();
    let before = s.vx.clone();
    let t = BoidsState::on_tick(s, &mut c);
    assert_eq!(t.x[0], 0);
    assert!(t.vx[0] >= 0);
    assert_ne!(t.vx, before);
    assert!(t
        .trigger_types
        .iter()
        .any(|v| *v == TileTriggerType::Activate || *v == TileTriggerType::Stable));
}

#[test]
fn scatter_velocity_only_and_seed_activates() {
    let mut c = ctx();
    let s = BoidsState::init(serde_json::json!({"flockSize":3})).unwrap();
    let pos = (s.x.clone(), s.y.clone());
    let scattered = BoidsState::on_input(
        s,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "scatterFlock".into(),
        }),
        &mut c,
    );
    assert_eq!((scattered.x.clone(), scattered.y.clone()), pos);
    assert!(!scattered.trigger_types.contains(&TileTriggerType::Activate));
    let mut empty =
        BoidsState::restore(serde_json::json!({"activeCount":1,"x":[0],"y":[0]})).unwrap();
    empty.x[0] = 100;
    empty.y[0] = 100;
    let seeded = BoidsState::on_input(
        empty,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "seedFlock".into(),
        }),
        &mut c,
    );
    assert_eq!(seeded.x[0], 48);
    assert!(seeded.trigger_types.contains(&TileTriggerType::Activate));
}

#[test]
fn zero_steering_leaves_every_boid_on_its_course() {
    let s = BoidsState::init(serde_json::json!({"flockSize":2,"x":[40,48],"y":[40,40],"vx":[3,-2],"vy":[1,2],"separationPct":0,"alignmentPct":0,"cohesionPct":0})).unwrap();
    assert_eq!(
        (s.separation_pct, s.alignment_pct, s.cohesion_pct),
        (0, 0, 0)
    );
    let t = BoidsState::on_tick(s, &mut ctx());
    assert_eq!((&t.vx[..2], &t.vy[..2]), (&[3, -2][..], &[1, 2][..]));
}

#[test]
fn a_full_flock_pressing_on_one_boid_pushes_it_away_at_full_speed() {
    let mut x = vec![48; MAX_BOIDS];
    x[0] = 40;
    let s = BoidsState::init(serde_json::json!({"flockSize":MAX_BOIDS,"x":x,"y":vec![40; MAX_BOIDS],"vx":vec![0; MAX_BOIDS],"vy":vec![1; MAX_BOIDS],"separationPct":100,"alignmentPct":0,"cohesionPct":0})).unwrap();
    let t = BoidsState::on_tick(s, &mut ctx());
    assert_eq!(t.vx[0], -SPEED);
}

fn seeded_flock(seed: u64) -> BoidsState {
    crate::behavior_random::LayerRandom::new(Some(seed)).scope(|| {
        let mut c = BehaviorContext::new();
        let mut s = BoidsState::init(Value::Null).unwrap();
        for action in ["scatterFlock", "seedFlock"] {
            s = BoidsState::on_input(
                s,
                DeviceInput::BehaviorAction(BehaviorActionInput {
                    action_type: action.into(),
                }),
                &mut c,
            );
            s = BoidsState::on_tick(s, &mut c);
        }
        s
    })
}

#[test]
fn the_start_flock_scatter_and_seed_follow_the_seed() {
    assert_eq!(seeded_flock(5), seeded_flock(5));
    assert!((0..5).any(|seed| seeded_flock(seed) != seeded_flock(5)));
}

#[test]
fn a_press_moves_the_nearest_boid_and_keeps_the_flock_size() {
    let s = BoidsState::init(serde_json::json!({ "flockSize": 3 })).unwrap();
    let pressed = BoidsState::on_input(s, DeviceInput::GridPress { x: 7, y: 7 }, &mut ctx());
    assert_eq!(pressed.active_count, 3);
    assert!(occupancy(&pressed)[grid_index(7, 7)]);
}
