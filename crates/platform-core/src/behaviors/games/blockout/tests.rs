use super::wall::ROW_HUES;
use super::*;
use crate::behavior_random::LayerRandom;
use serde_json::json;

/// Runs `test` on a seeded layer stream, so serves and CPU plans replay exactly.
fn seeded<R>(test: impl FnOnce() -> R) -> R {
    LayerRandom::new(Some(1)).scope(test)
}

fn context() -> BehaviorContext {
    BehaviorContext::new()
}

fn trigger(state: &BlockoutState, x: usize, y: usize) -> TileTriggerType {
    state.trigger_types[grid_index(x, y)]
}

/// A row in color `hue` with a block in every column `block` keeps.
fn row(hue: u8, block: impl Fn(usize) -> bool) -> BlockRow {
    BlockRow {
        blocks: (0..GRID_WIDTH).map(block).collect(),
        hue,
    }
}

fn with_ball(mut state: BlockoutState, ball: Ball) -> BlockoutState {
    state.ball = Some(ball);
    state
}

#[test]
fn default_wall_paddle_and_ball() {
    seeded(|| {
        let state = BlockoutState::init(Value::Null).unwrap();
        assert_eq!(
            state.rows,
            vec![row(0, |_| true), row(1, |_| true), row(2, |_| true)]
        );
        assert_eq!(state.paddle, 2);
        assert_eq!(state.row_spawn, "new");
        let ball = state.ball.unwrap();
        assert_eq!((ball.x, ball.y, ball.vy), (3, 1, 1));
        let model = BlockoutState::render_model(&state);
        assert_eq!(model.tiles.iter().filter(|tile| **tile).count(), 28);
        let colors = model.tile_colors.unwrap();
        assert_eq!(colors[grid_index(0, 7)], ROW_HUES[0]);
        assert_eq!(colors[grid_index(0, 5)], ROW_HUES[2]);
        assert_eq!(colors[grid_index(2, 0)], WHITE);
        assert_eq!(colors[grid_index(3, 1)], YELLOW);
        assert_eq!(colors[grid_index(3, 3)], BACKGROUND);
    });
}

#[test]
fn a_block_hit_breaks_it_with_a_one_step_flash_and_turns_the_ball() {
    seeded(|| {
        let state = with_ball(
            BlockoutState::init(Value::Null).unwrap(),
            Ball {
                x: 3,
                y: 4,
                vx: 0,
                vy: 1,
            },
        );
        let state = BlockoutState::on_tick(state, &mut context());
        assert_eq!(state.rows[2], row(2, |x| x != 3));
        assert_eq!(trigger(&state, 3, 5), TileTriggerType::Activate);
        let model = BlockoutState::render_model(&state);
        assert!(model.tiles[grid_index(3, 5)]);
        assert_eq!(model.tile_colors.unwrap()[grid_index(3, 5)], ROW_HUES[2]);
        assert_eq!(
            state.ball,
            Some(Ball {
                x: 3,
                y: 3,
                vx: 0,
                vy: -1
            })
        );
        assert_eq!(trigger(&state, 3, 3), TileTriggerType::Activate);
        let state = BlockoutState::on_tick(state, &mut context());
        assert_eq!(state.flash, None);
        assert_eq!(trigger(&state, 3, 5), TileTriggerType::Deactivate);
        assert!(!BlockoutState::render_model(&state).tiles[grid_index(3, 5)]);
    });
}

#[test]
fn a_cleared_row_drops_a_new_row_on_top_and_pushes_the_rest_down_silently() {
    seeded(|| {
        for (mode, spawned) in [
            ("new", TileTriggerType::Activate),
            ("stable", TileTriggerType::Stable),
        ] {
            let mut state = BlockoutState::init(json!({ "rowSpawn": mode })).unwrap();
            state.rows = vec![row(0, |_| true), row(1, |_| true), row(2, |x| x == 3)];
            let state = BlockoutState::on_tick(
                with_ball(
                    state,
                    Ball {
                        x: 3,
                        y: 4,
                        vx: 0,
                        vy: 1,
                    },
                ),
                &mut context(),
            );
            assert_eq!(
                state.rows,
                vec![row(5, |_| true), row(0, |_| true), row(1, |_| true)]
            );
            assert_eq!(state.rows_cleared, 1);
            assert_eq!(trigger(&state, 3, 5), TileTriggerType::Activate);
            assert_eq!(trigger(&state, 0, 5), TileTriggerType::Stable);
            assert_eq!(trigger(&state, 0, 6), TileTriggerType::Stable);
            assert_eq!(trigger(&state, 0, 7), spawned, "{mode}");
            let colors = BlockoutState::render_model(&state).tile_colors.unwrap();
            assert_eq!(colors[grid_index(0, 7)], ROW_HUES[5]);
        }
    });
}

#[test]
fn a_paddle_hit_bounces_up_and_refires_the_struck_tile() {
    seeded(|| {
        let mut state = with_ball(
            BlockoutState::init(Value::Null).unwrap(),
            Ball {
                x: 3,
                y: 1,
                vx: 1,
                vy: -1,
            },
        );
        state.paddle = 3;
        state.plan = CpuPlan {
            miss: false,
            aim: 1,
        };
        let state = BlockoutState::on_tick(state, &mut context());
        assert_eq!(state.paddle, 3);
        assert_eq!(
            state.ball,
            Some(Ball {
                x: 3,
                y: 2,
                vx: 0,
                vy: 1
            })
        );
        assert_eq!(trigger(&state, 4, 0), TileTriggerType::Activate);
        assert_eq!(trigger(&state, 3, 0), TileTriggerType::Stable);
    });
}

#[test]
fn a_missed_ball_serves_again_after_a_pause() {
    seeded(|| {
        let mut state = with_ball(
            BlockoutState::init(Value::Null).unwrap(),
            Ball {
                x: 0,
                y: 1,
                vx: -1,
                vy: -1,
            },
        );
        state.paddle = 5;
        state.plan = CpuPlan { miss: true, aim: 0 };
        state = BlockoutState::on_tick(state, &mut context());
        assert_eq!(state.ball.map(|ball| (ball.x, ball.y)), Some((1, 0)));
        state = BlockoutState::on_tick(state, &mut context());
        assert_eq!(state.ball, None);
        assert_eq!(trigger(&state, 1, 0), TileTriggerType::Deactivate);
        state = BlockoutState::on_tick(state, &mut context());
        assert_eq!(state.ball, None);
        state = BlockoutState::on_tick(state, &mut context());
        let ball = state.ball.unwrap();
        assert_eq!((ball.x, ball.y), (state.paddle + 1, 1));
    });
}

#[test]
fn a_perfect_cpu_never_drops_the_ball() {
    for start_rows in 1..=MAX_ROWS {
        LayerRandom::new(Some(5)).scope(|| {
            let mut state =
                BlockoutState::init(json!({ "cpuSkillPct": 100, "startRows": start_rows }))
                    .unwrap();
            for tick in 0..3000 {
                state = BlockoutState::on_tick(state, &mut context());
                assert!(
                    state.ball.is_some_and(|ball| ball.y > 0),
                    "{start_rows} rows, tick {tick}"
                );
            }
            if start_rows == 3 {
                assert!(state.rows_cleared > 5, "{}", state.rows_cleared);
            }
        });
    }
}

#[test]
fn seeded_games_replay_exactly() {
    let run = || {
        LayerRandom::new(Some(11)).scope(|| {
            let mut state = BlockoutState::init(Value::Null).unwrap();
            (0..500)
                .map(|_| {
                    state = BlockoutState::on_tick(state.clone(), &mut context());
                    state.clone()
                })
                .collect::<Vec<_>>()
        })
    };
    assert_eq!(run(), run());
}

#[test]
fn presses_add_blocks_in_the_wall_and_nudge_the_paddle_below_it() {
    seeded(|| {
        let mut state = BlockoutState::init(Value::Null).unwrap();
        state.rows[1] = row(1, |x| x != 3);
        let state =
            BlockoutState::on_input(state, DeviceInput::GridPress { x: 3, y: 6 }, &mut context());
        assert_eq!(state.rows[1], row(1, |_| true));
        assert_eq!(trigger(&state, 3, 6), TileTriggerType::Activate);
        let state =
            BlockoutState::on_input(state, DeviceInput::GridPress { x: 7, y: 2 }, &mut context());
        assert_eq!(state.paddle, 3);
        assert_eq!(trigger(&state, 5, 0), TileTriggerType::Activate);
        assert_eq!(trigger(&state, 2, 0), TileTriggerType::Deactivate);
    });
}

#[test]
fn new_wall_refills_and_serves() {
    seeded(|| {
        let mut state = BlockoutState::init(json!({ "startRows": 2 })).unwrap();
        state.rows = vec![row(4, |x| x == 0), row(5, |x| x == 1)];
        let state = BlockoutState::on_input(
            state,
            DeviceInput::BehaviorAction(BehaviorActionInput {
                action_type: "newWall".into(),
            }),
            &mut context(),
        );
        assert_eq!(state.rows, vec![row(0, |_| true), row(1, |_| true)]);
        assert_eq!(trigger(&state, 4, 7), TileTriggerType::Activate);
    });
}

#[test]
fn settings_clamp_and_round_trip() {
    seeded(|| {
        let state = BlockoutState::init(json!({ "startRows": 9, "rowSpawn": "sideways" })).unwrap();
        assert_eq!((state.start_rows, state.row_spawn.as_str()), (3, "new"));
        assert_eq!(state.rows.len(), 3);
        let restored = BlockoutState::restore(BlockoutState::save(&state).unwrap()).unwrap();
        assert_eq!(restored, state);
    });
}

#[test]
fn a_saved_wall_narrower_than_the_grid_loads_as_a_full_wall_and_keeps_the_rest() {
    seeded(|| {
        let mut state =
            BlockoutState::init(json!({ "cpuSkillPct": 40, "rowSpawn": "stable" })).unwrap();
        state.rows[0] = row(0, |x| x != 1);
        state.paddle = 4;
        let saved = BlockoutState::save(&state).unwrap();
        let mut narrow = saved.clone();
        narrow["rows"][1]["blocks"] = json!([true, true, true, true]);
        let loaded = BlockoutState::restore(narrow).unwrap();
        assert_eq!(loaded.rows, BlockoutState::init(Value::Null).unwrap().rows);
        let whole = BlockoutState::restore(saved).unwrap();
        assert_eq!(
            loaded,
            BlockoutState {
                rows: loaded.rows.clone(),
                trigger_types: loaded.trigger_types.clone(),
                ..whole
            }
        );
    });
}

#[test]
fn a_struck_paddle_and_a_broken_block_play_louder_than_the_rest() {
    let played = |ball: Value, y| {
        let state = BlockoutState::restore(json!({ "paddle": 2, "ball": ball })).unwrap();
        let state = BlockoutState::on_tick(state, &mut BehaviorContext::new());
        let model = BlockoutState::render_model(&state);
        [2, 3].map(|x| model.tile_intensity(x, y))
    };
    let falling = json!({ "x": 3, "y": 1, "vx": 0, "vy": -1 });
    assert_eq!(played(falling, 0), [96, 120]);
    let rising = json!({ "x": 3, "y": 4, "vx": 0, "vy": 1 });
    assert_eq!(played(rising, 5), [96, 120]);
}
