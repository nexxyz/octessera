use super::*;
use crate::behavior::{BehaviorActionInput, BehaviorContext, DeviceInput, TileTriggerType};
use serde_json::json;

fn context() -> BehaviorContext {
    BehaviorContext::new()
}

fn assert_tail_activity(mut state: ReactionDiffusionState) {
    let mut ctx = context();
    let mut consecutive_empty = 0;
    let mut consecutive_full = 0;
    let mut tail = std::collections::HashSet::new();
    for tick in 1..=300 {
        state = ReactionDiffusionState::on_tick(state, &mut ctx);
        let tiles = ReactionDiffusionState::render_model(&state).tiles;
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
        if tick > 236 {
            tail.insert(tiles);
        }
    }
    assert!(
        tail.len() >= 8,
        "{} frames in the last 64 ticks",
        tail.len()
    );
}

#[test]
fn menu_palette_normalize_serialize() {
    let menu = ReactionDiffusionState::config_menu();
    assert_eq!(menu[0].key, "feedPct");
    assert_eq!(menu[1].key, "killPct");
    assert_eq!(menu[2].key, "diffusionPct");
    assert_eq!(menu[3].key, "reactionPct");
    assert_eq!(menu[4].key, "seedInterval");
    assert_eq!(menu[5].key, "spawnStep");
    assert_eq!(menu[6].key, "seedChemicals");
    assert_eq!(menu[7].key, "clearChemicals");
    let state = ReactionDiffusionState::init(
        json!({"a":[300,"bad"],"b":[40],"feedPct":200,"seedInterval":200,"spawnStep":200}),
    )
    .unwrap();
    assert_eq!(state.a.len(), TILE_COUNT);
    assert_eq!(state.a[0], 255);
    assert_eq!(state.a[1], 255);
    assert_eq!(state.b[0], 40);
    assert_eq!(state.feed_pct, 100);
    assert_eq!(state.seed_interval, 64);
    assert_eq!(state.spawn_step, 63);
    assert!(state
        .trigger_types
        .iter()
        .all(|t| *t != TileTriggerType::Activate));
    let value = ReactionDiffusionState::save(&state).unwrap();
    assert!(value.get("triggerTypes").is_none());
    assert!(value.get("tickCounter").is_none());
    let restored = ReactionDiffusionState::restore(value.clone()).unwrap();
    assert_eq!(ReactionDiffusionState::save(&restored).unwrap(), value);
}

#[test]
fn default_seed_interval_keeps_reaction_visible_with_bounded_pulses() {
    crate::behavior_random::LayerRandom::new(Some(1)).scope(|| {
        let mut ctx = context();
        let mut state = ReactionDiffusionState::init(json!({})).unwrap();
        let mut pulse_counts = Vec::new();
        for _ in 0..128 {
            state = ReactionDiffusionState::on_tick(state, &mut ctx);
            let activates = state
                .trigger_types
                .iter()
                .filter(|trigger| **trigger == TileTriggerType::Activate)
                .count();
            if activates > 0 {
                pulse_counts.push(activates);
            }
        }
        assert!(state.b.iter().filter(|value| **value >= VISIBLE).count() > 0);
        assert!(pulse_counts.len() >= 4);
        assert!(pulse_counts.iter().all(|count| *count < TILE_COUNT / 2));
    });
}

#[test]
fn defaults_keep_tail_activity_bounded_through_300_ticks() {
    crate::behavior_random::LayerRandom::new(Some(1)).scope(|| {
        assert_tail_activity(ReactionDiffusionState::init(json!({})).unwrap());
    });
}

#[test]
fn grid_press_seed_and_clear_trigger_contract() {
    crate::behavior_random::LayerRandom::new(Some(1)).scope(|| {
        let mut ctx = context();
        let state = ReactionDiffusionState::init(json!({})).unwrap();
        let pressed = ReactionDiffusionState::on_input(
            state,
            DeviceInput::GridPress { x: 0, y: 0 },
            &mut ctx,
        );
        assert_eq!(pressed.b[grid_index(0, 0)], 160);
        assert_eq!(pressed.a[grid_index(0, 0)], 175);
        assert_eq!(
            pressed.trigger_types[grid_index(0, 0)],
            TileTriggerType::Activate
        );
        assert!(pressed.b[grid_index(1, 0)] < VISIBLE);
        assert_eq!(
            pressed.trigger_types[grid_index(1, 0)],
            TileTriggerType::None
        );
        let seeded = ReactionDiffusionState::on_input(
            pressed.clone(),
            DeviceInput::BehaviorAction(BehaviorActionInput {
                action_type: "seedChemicals".into(),
            }),
            &mut ctx,
        );
        assert_eq!(
            seeded.trigger_types[grid_index(3, 3)],
            TileTriggerType::Activate
        );
        let cleared = ReactionDiffusionState::on_input(
            seeded,
            DeviceInput::BehaviorAction(BehaviorActionInput {
                action_type: "clearChemicals".into(),
            }),
            &mut ctx,
        );
        assert_eq!(cleared.b.iter().sum::<u8>(), 0);
        assert_eq!(
            cleared.trigger_types[grid_index(0, 0)],
            TileTriggerType::Deactivate
        );
    });
}

#[test]
fn integer_tick_uses_start_snapshot_thresholds_and_edges() {
    crate::behavior_random::LayerRandom::new(Some(1)).scope(|| {
        let mut ctx = context();
        let mut b = vec![0; TILE_COUNT];
        b[grid_index(1, 1)] = 140;
        let state = ReactionDiffusionState::init(
            json!({"b":b,"feedPct":0,"killPct":0,"diffusionPct":0,"reactionPct":50}),
        )
        .unwrap();
        let ticked = ReactionDiffusionState::on_tick(state, &mut ctx);
        assert!(ticked.b[grid_index(1, 1)] > 140);
        assert_eq!(
            ticked.trigger_types[grid_index(1, 1)],
            TileTriggerType::Stable
        );
        let mut b = vec![0; TILE_COUNT];
        b[grid_index(0, 0)] = VISIBLE + 4;
        let mut edge = ReactionDiffusionState::init(
            json!({"b":b,"feedPct":0,"killPct":100,"diffusionPct":100,"reactionPct":0}),
        )
        .unwrap();
        edge.played = crate::behaviors::native_impl::grid_transitions::PlayedTiles::all_sounding();
        let edge = ReactionDiffusionState::on_tick(edge, &mut ctx);
        assert!(edge.b[grid_index(0, 0)] < VISIBLE);
        assert_eq!(edge.b[grid_index(7, 7)], 0);
        assert_eq!(
            edge.trigger_types[grid_index(0, 0)],
            TileTriggerType::Deactivate
        );
        assert!(edge.b.iter().all(|value| *value < VISIBLE));
    });
}

#[test]
fn a_seeded_reaction_usually_keeps_itself_going_without_more_splashes() {
    let alive = (1..=20)
        .filter(|seed| {
            let mut random = crate::behavior_random::LayerRandom::new(Some(*seed));
            random.scope(|| {
                let mut ctx = context();
                let mut state = ReactionDiffusionState::init(json!({ "seedInterval": 0 })).unwrap();
                for _ in 0..150 {
                    state = ReactionDiffusionState::on_tick(state, &mut ctx);
                }
                state.b.iter().any(|b| *b >= VISIBLE)
            })
        })
        .count();
    assert!(alive >= 12, "{alive} of 20 streams still react");
}

#[test]
fn interval_4_step_0_splashes_first_on_steps_0_4_and_8_like_the_other_behaviors() {
    let mut ctx = context();
    let mut state = ReactionDiffusionState::init(json!({
        "b": [0], "killPct": 100, "seedInterval": 4, "spawnStep": 0
    }))
    .unwrap();
    let mut splashes = Vec::new();
    for step in 0..9 {
        state = ReactionDiffusionState::on_tick(state, &mut ctx);
        if state.trigger_types.contains(&TileTriggerType::Activate) {
            splashes.push(step);
        }
    }
    assert_eq!(splashes, [0, 4, 8]);
}

#[test]
fn a_higher_concentration_plays_louder() {
    let mut b = vec![0; TILE_COUNT];
    (b[0], b[1]) = (100, 230);
    let state = ReactionDiffusionState::restore(serde_json::json!({ "b": b })).unwrap();
    let model = ReactionDiffusionState::render_model(&state);
    assert_eq!([0, 1].map(|x| model.tile_intensity(x, 0)), [77, 119]);
}
