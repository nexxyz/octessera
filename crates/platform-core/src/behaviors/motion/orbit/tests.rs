use super::*;
use crate::behaviors::native_impl::grid_transitions::TILE_COUNT;

fn ctx() -> BehaviorContext {
    BehaviorContext::new()
}

#[test]
fn menu_palette_normalize_serialize() {
    let m = OrbitState::config_menu();
    assert_eq!(m[0].key, "particleCount");
    assert_eq!(m[0].max, Some(16));
    assert_eq!(m[3].key, "repelMode");
    assert_eq!(m[4].key, "nudgeAttractor");
    assert_eq!(m.len(), 5);
    let s=OrbitState::restore(serde_json::json!({"x":[999],"y":[-1],"vx":[99],"vy":[-99],"particleCount":99,"attractorX":999,"attractorY":-1,"repelMode":"bad","tickCounter":9,"triggerTypes":["activate"]})).unwrap();
    assert_eq!(s.x[0], WORLD_MAX_X);
    assert_eq!(s.y[0], 0);
    assert_eq!(s.vx[0], SPEED);
    assert_eq!(s.vy[0], -SPEED);
    assert_eq!(s.active_count, MAX_PARTICLES);
    assert_eq!(s.repel_mode, "off");
    assert_eq!(s.tick_counter, 0);
    assert!(!s.trigger_types.contains(&TileTriggerType::Activate));
    let v = OrbitState::save(&s).unwrap();
    assert!(v.get("triggerTypes").is_none());
    assert!(v.get("tickCounter").is_none());
    assert_eq!(
        OrbitState::save(&OrbitState::restore(v.clone()).unwrap()).unwrap(),
        v
    );
    let model = OrbitState::render_model(&s);
    assert_eq!(model.palette.active, [255, 210, 120]);
    assert_eq!(model.palette.inactive, crate::palette::BLACK);

    let initialized = OrbitState::init(serde_json::json!({})).unwrap();
    assert!(!initialized
        .trigger_types
        .contains(&TileTriggerType::Activate));
}

#[test]
fn grid_press_forces_attractor_activate() {
    let mut c = ctx();
    let s = OrbitState::init(serde_json::json!({"particleCount":4})).unwrap();
    let s = OrbitState::on_input(s, DeviceInput::GridPress { x: 2, y: 3 }, &mut c);
    assert_eq!(s.attractor_x, 32);
    assert_eq!(s.attractor_y, 48);
    assert_eq!(s.trigger_types[grid_index(2, 3)], TileTriggerType::Activate);
}

#[test]
fn tick_reflects_and_orbit_changes_velocity() {
    let mut c = ctx();
    let s=OrbitState::init(serde_json::json!({"particleCount":1,"x":[0],"y":[16],"vx":[-14],"vy":[0],"attractorX":64,"attractorY":64,"attractionPct":100,"orbitPct":100})).unwrap();
    let t = OrbitState::on_tick(s, &mut c);
    assert_eq!(t.x[0], 0);
    assert!(t.vx[0] >= 0);
    assert_ne!(t.vy[0], 0);
}

#[test]
fn the_start_ring_and_nudge_are_deterministic() {
    let mut c = ctx();
    let reset = OrbitState::init(serde_json::json!({"particleCount":2})).unwrap();
    assert_eq!(reset.attractor_x, 64);
    let nudge = OrbitState::on_input(
        reset.clone(),
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "nudgeAttractor".into(),
        }),
        &mut c,
    );
    let push = (
        nudge.attractor_vx - reset.attractor_vx,
        nudge.attractor_vy - reset.attractor_vy,
    );
    assert!([(2, -1), (1, 2), (-2, 1), (-1, -2)].contains(&push));
    assert!(!nudge.trigger_types.contains(&TileTriggerType::Activate));
}

#[test]
fn zero_attraction_and_orbit_leave_every_particle_on_its_course() {
    let s = OrbitState::init(serde_json::json!({"particleCount":1,"x":[40],"y":[40],"vx":[3],"vy":[1],"attractionPct":0,"orbitPct":0})).unwrap();
    assert_eq!((s.attraction_pct, s.orbit_pct), (0, 0));
    let t = OrbitState::on_tick(s, &mut ctx());
    assert_eq!((t.vx[0], t.vy[0]), (3, 1));
}

#[test]
fn attractor_only_tiles_are_stable_and_every_sounding_tile_going_dark_plays_its_off() {
    let mut c = ctx();
    let mut s = OrbitState::init(serde_json::json!({"particleCount":3})).unwrap();
    for step in 0..120 {
        let before = OrbitState::render_model(&s).tiles;
        let sounding = (0..TILE_COUNT)
            .map(|index| s.played.sounds(index))
            .collect::<Vec<_>>();
        s = if step % 9 == 4 {
            OrbitState::on_input(
                s,
                DeviceInput::GridPress {
                    x: step % GRID_WIDTH,
                    y: (step / 3) % GRID_HEIGHT,
                },
                &mut c,
            )
        } else {
            OrbitState::on_tick(s, &mut c)
        };
        let after = OrbitState::render_model(&s).tiles;
        let particles = occupancy(&s);
        for i in 0..TILE_COUNT {
            let trigger = s.trigger_types[i];
            // An input and the step after it play what the input changed as the engine folds it.
            if step % 9 != 4 && step % 9 != 5 {
                assert_eq!(
                    trigger == TileTriggerType::Deactivate,
                    sounding[i] && before[i] && !after[i],
                    "step {step}: tile {i} Off disagrees with a sounding tile going dark"
                );
            }
            if after[i] && !particles[i] && trigger != TileTriggerType::Activate {
                assert_eq!(trigger, TileTriggerType::Stable, "step {step}: tile {i}");
            }
            if trigger == TileTriggerType::Activate {
                assert!(after[i], "step {step}: tile {i} activates dark");
            }
        }
    }
}

fn seeded_orbit(seed: u64) -> OrbitState {
    crate::behavior_random::LayerRandom::new(Some(seed)).scope(|| {
        let mut c = ctx();
        let mut s = OrbitState::init(Value::Null).unwrap();
        for _ in 0..2 {
            s = OrbitState::on_input(
                s,
                DeviceInput::BehaviorAction(BehaviorActionInput {
                    action_type: "nudgeAttractor".into(),
                }),
                &mut c,
            );
            s = OrbitState::on_tick(s, &mut c);
        }
        s
    })
}

#[test]
fn the_start_ring_and_nudges_follow_the_seed() {
    assert_eq!(seeded_orbit(5), seeded_orbit(5));
    assert!((0..5).any(|seed| seeded_orbit(seed) != seeded_orbit(5)));
}

#[test]
fn a_faster_particle_plays_louder() {
    let state = OrbitState::restore(serde_json::json!({
        "x": [16, 80], "y": [16, 80], "vx": [4, 12], "vy": [0, 0], "activeCount": 2, "particleCount": 2,
    }))
    .unwrap();
    let model = OrbitState::render_model(&state);
    assert_eq!([1, 5].map(|at| model.tile_intensity(at, at)), [58, 83]);
}
