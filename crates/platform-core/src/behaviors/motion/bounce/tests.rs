use super::*;
use crate::behaviors::native_impl::tile_strength::default_intensities;

#[test]
fn empty_config_seeds_deterministic_ball_and_autospawns_are_bounded() {
    let mut context = BehaviorContext::new();
    let mut a = BounceState::init(serde_json::json!({})).unwrap();
    let mut b = BounceState::init(serde_json::json!({})).unwrap();
    assert_eq!(a.balls, b.balls);
    assert_eq!(a.balls.len(), 1);
    let mut max_activates = 0;
    for _ in 0..40 {
        a = BounceState::on_tick(a, &mut context);
        b = BounceState::on_tick(b, &mut context);
        assert_eq!(a.balls, b.balls);
        max_activates = max_activates.max(
            a.trigger_types
                .iter()
                .filter(|trigger| **trigger == TileTriggerType::Activate)
                .count(),
        );
    }
    assert!(max_activates <= 8);
}

#[test]
fn ball_moves_bounces_and_max_balls_limits_spawns() {
    let mut context = BehaviorContext::new();
    let state = BounceState {
        balls: vec![Ball {
            x: 1.0,
            y: 1.0,
            vx: 1.0,
            vy: 0.5,
        }],
        tiles: vec![false; TILE_COUNT],
        trigger_types: vec![TileTriggerType::None; TILE_COUNT],
        intensities: default_intensities(),
        max_balls: 1,
        spawn_interval: 0,
        spawn_step: 0,
        tick_counter: 0,
    };
    let ticked = BounceState::on_tick(state, &mut context);
    assert_eq!(ticked.balls[0].x, 2.0);
    assert_eq!(ticked.balls[0].y, 1.5);
    assert!(ticked.tiles[grid_index(2, 2)]);

    let state = BounceState {
        balls: vec![Ball {
            x: 7.5,
            y: 1.0,
            vx: 1.0,
            vy: 0.0,
        }],
        tiles: vec![false; TILE_COUNT],
        trigger_types: vec![TileTriggerType::None; TILE_COUNT],
        intensities: default_intensities(),
        max_balls: 1,
        spawn_interval: 0,
        spawn_step: 0,
        tick_counter: 0,
    };
    let ticked = BounceState::on_tick(state, &mut context);
    assert!(ticked.balls[0].vx < 0.0);
    assert!(ticked.balls[0].x <= (GRID_WIDTH - 1) as f32);

    let limited = BounceState::on_input(
        ticked.clone(),
        DeviceInput::GridPress { x: 2, y: 2 },
        &mut context,
    );
    assert_eq!(limited.balls.len(), ticked.balls.len());
}

fn one_ball(x: f32, y: f32, vx: f32, vy: f32) -> BounceState {
    BounceState {
        balls: vec![Ball { x, y, vx, vy }],
        tiles: vec![false; TILE_COUNT],
        trigger_types: vec![TileTriggerType::None; TILE_COUNT],
        intensities: default_intensities(),
        max_balls: 1,
        spawn_interval: 0,
        spawn_step: 0,
        tick_counter: 0,
    }
}

#[test]
fn both_walls_of_each_axis_reflect_alike() {
    let mut context = BehaviorContext::new();
    let last_x = (GRID_WIDTH - 1) as f32;
    let last_y = (GRID_HEIGHT - 1) as f32;
    let mut low = one_ball(0.125, 0.375, -0.75, -0.5);
    let mut high = one_ball(last_x - 0.125, last_y - 0.375, 0.75, 0.5);
    for step in 0..24 {
        low = BounceState::on_tick(low, &mut context);
        high = BounceState::on_tick(high, &mut context);
        let (low_ball, high_ball) = (&low.balls[0], &high.balls[0]);
        assert_eq!(
            (high_ball.x, high_ball.y, high_ball.vx, high_ball.vy),
            (
                last_x - low_ball.x,
                last_y - low_ball.y,
                -low_ball.vx,
                -low_ball.vy
            ),
            "step {step}"
        );
        let tile = |state: &BounceState| state.tiles.iter().position(|tile| *tile).unwrap();
        assert_eq!(tile(&high), TILE_COUNT - 1 - tile(&low), "step {step}");
    }
}

#[test]
fn bounce_render_and_config_menu_match_contract() {
    let state = BounceState::init(serde_json::json!({ "balls": [] })).unwrap();
    let model = BounceState::render_model(&state);
    assert_eq!(model.trigger_types.as_ref().unwrap().len(), TILE_COUNT);
    assert_eq!(
        BounceState::config_menu()
            .iter()
            .map(|item| item.key.as_str())
            .collect::<Vec<_>>(),
        vec![
            "spawnInterval",
            "spawnStep",
            "maxBalls",
            "addBall",
            "clearGrid"
        ]
    );
}

#[test]
fn a_press_at_max_balls_moves_the_nearest_ball() {
    let mut context = BehaviorContext::new();
    let s = BounceState::init(serde_json::json!({ "maxBalls": 1, "spawnInterval": 0 })).unwrap();
    let pressed = BounceState::on_input(s, DeviceInput::GridPress { x: 6, y: 5 }, &mut context);
    assert_eq!(pressed.balls.len(), 1);
    assert_eq!((pressed.balls[0].x, pressed.balls[0].y), (6.0, 5.0));
    let added = BounceState::on_input(
        pressed.clone(),
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "addBall".into(),
        }),
        &mut context,
    );
    assert_eq!(added, pressed);
}

#[test]
fn a_lower_max_balls_drops_the_extra_balls_with_their_offs() {
    let mut context = BehaviorContext::new();
    let mut s =
        BounceState::init(serde_json::json!({ "maxBalls": 8, "spawnInterval": 0 })).unwrap();
    for x in 0..6 {
        s = BounceState::on_input(s, DeviceInput::GridPress { x, y: x }, &mut context);
    }
    s = BounceState::on_tick(s, &mut context);
    let lit_before = s.tiles.clone();
    BounceState::set_setting(&mut s, "maxBalls", &serde_json::json!(2));
    let s = BounceState::on_tick(s, &mut context);
    assert_eq!(s.balls.len(), 2);
    for (index, lit) in lit_before.iter().enumerate() {
        if *lit && !s.tiles[index] {
            assert_eq!(s.trigger_types[index], TileTriggerType::Deactivate);
        }
    }
    assert!(s.tiles.iter().filter(|lit| **lit).count() <= 2);
}

#[test]
fn a_press_lights_its_ball_at_once_instead_of_at_the_next_step() {
    let state = BounceState::init(serde_json::json!({})).unwrap();
    let pressed = BounceState::on_input(
        state,
        DeviceInput::GridPress { x: 6, y: 6 },
        &mut BehaviorContext::new(),
    );
    assert!(pressed.tiles[grid_index(6, 6)]);
    assert_eq!(
        pressed.trigger_types[grid_index(6, 6)],
        TileTriggerType::Activate
    );
}

#[test]
fn a_faster_ball_plays_louder() {
    let state = BounceState::restore(serde_json::json!({ "balls": [
        { "x": 1.0, "y": 1.0, "vx": 0.2, "vy": 0.0 },
        { "x": 5.0, "y": 5.0, "vx": 0.9, "vy": -0.9 },
        { "x": 5.0, "y": 5.0, "vx": 0.1, "vy": 0.0 },
    ] }))
    .unwrap();
    let model = BounceState::render_model(&state);
    assert_eq!([1, 5].map(|at| model.tile_intensity(at, at)), [56, 117]);
}
