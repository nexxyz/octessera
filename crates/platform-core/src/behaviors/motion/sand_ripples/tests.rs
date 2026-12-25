use super::*;
use crate::behavior::{BehaviorActionInput, BehaviorContext, DeviceInput, TileTriggerType};
use serde_json::json;
fn context() -> BehaviorContext {
    BehaviorContext::new()
}
#[test]
fn menu_serialization() {
    let menu = SandRipplesState::config_menu();
    assert_eq!(menu[0].key, "windStrengthPct");
    assert_eq!(menu[5].key, "seedDunes");
    let s = SandRipplesState::init(
        json!({"sand":[300],"crest":[8],"windDir":"bogus","windStrengthPct":200,"gustTicks":9}),
    )
    .unwrap();
    assert_eq!(s.sand[0], 255);
    assert_eq!(s.wind_dir, "east");
    assert_eq!(s.wind_strength_pct, 100);
    assert_eq!(s.gust_ticks, 0);
    assert!(s
        .trigger_types
        .iter()
        .all(|t| *t != TileTriggerType::Activate));
    let v = SandRipplesState::save(&s).unwrap();
    assert!(v.get("triggerTypes").is_none());
    assert!(v.get("tickCounter").is_none());
    assert!(v.get("gustTicks").is_none());
    assert_eq!(
        SandRipplesState::save(&SandRipplesState::restore(v.clone()).unwrap()).unwrap(),
        v
    )
}
#[test]
fn input_actions() {
    let mut ctx = context();
    let s = SandRipplesState::init(json!({})).unwrap();
    let p = SandRipplesState::on_input(s, DeviceInput::GridPress { x: 0, y: 0 }, &mut ctx);
    assert_eq!(p.sand[0], 96);
    assert_eq!(p.crest[0], 64);
    assert_eq!(p.trigger_types[0], TileTriggerType::Activate);
    let g = SandRipplesState::on_input(
        p,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "gust".into(),
        }),
        &mut ctx,
    );
    assert_eq!(g.gust_ticks, 1);
    let w = SandRipplesState::on_input(
        g,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "shiftWind".into(),
        }),
        &mut ctx,
    );
    assert_eq!(w.wind_dir, "north");
    let seeded = SandRipplesState::on_input(
        w,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "seedDunes".into(),
        }),
        &mut ctx,
    );
    assert_eq!(seeded.sand[grid_index(7, 6)], 120);
    assert_eq!(
        seeded.trigger_types[grid_index(7, 6)],
        TileTriggerType::Activate
    );
    let s = SandRipplesState::init(json!({"sand":[120],"crest":[0]})).unwrap();
    let p = SandRipplesState::on_input(s, DeviceInput::GridPress { x: 0, y: 0 }, &mut ctx);
    assert_eq!(p.trigger_types[0], TileTriggerType::Activate);
    let mut sand = vec![0; TILE_COUNT];
    let mut crest = vec![0; TILE_COUNT];
    sand[grid_index(0, 1)] = 120;
    crest[grid_index(0, 1)] = 0;
    let s = SandRipplesState::init(json!({"sand":sand,"crest":crest})).unwrap();
    let seeded = SandRipplesState::on_input(
        s,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "seedDunes".into(),
        }),
        &mut ctx,
    );
    assert_eq!(
        seeded.trigger_types[grid_index(0, 1)],
        TileTriggerType::Activate
    )
}
#[test]
fn transport_decay_and_sand_leaving_at_the_downwind_edge() {
    let mut ctx = context();
    let mut sand = vec![0; TILE_COUNT];
    sand[grid_index(0, 0)] = 100;
    let s=SandRipplesState::init(json!({"sand":sand,"windStrengthPct":100,"erosionPct":100,"depositionPct":100,"windDir":"east"})).unwrap();
    let t = SandRipplesState::on_tick(s, &mut ctx);
    assert!(t.sand[grid_index(1, 0)] > 0);
    assert!(t.crest[grid_index(1, 0)] > 0);
    let mut sand = vec![0; TILE_COUNT];
    sand[grid_index(0, 0)] = 100;
    let s = SandRipplesState::init(
        json!({"sand":sand,"windStrengthPct":0,"erosionPct":100,"windDir":"east"}),
    )
    .unwrap();
    let t = SandRipplesState::on_tick(s, &mut ctx);
    assert_eq!(t.sand[grid_index(0, 0)], 100);
    assert_eq!(t.sand[grid_index(1, 0)], 0);
    let mut sand = vec![0; TILE_COUNT];
    sand[grid_index(7, 0)] = 100;
    let s = SandRipplesState::init(
        json!({"sand":sand,"windStrengthPct":100,"erosionPct":100,"windDir":"east"}),
    )
    .unwrap();
    let t = SandRipplesState::on_tick(s, &mut ctx);
    assert_eq!(t.sand[grid_index(7, 0)], 75);
    assert_eq!(t.sand[grid_index(0, 1)], 0);
    let s = SandRipplesState::init(json!({"crest":[16],"windStrengthPct":0})).unwrap();
    let t = SandRipplesState::on_tick(s, &mut ctx);
    assert_eq!(t.crest[0], 15);
    assert_eq!(t.trigger_types[0], TileTriggerType::Deactivate)
}

#[test]
fn default_self_sustains_with_bounded_renewal() {
    let mut ctx = context();
    let mut state = SandRipplesState::init(json!({})).unwrap();
    let mut final_frames = Vec::new();
    let mut full_run = 0usize;
    let mut empty_run = 0usize;
    for _ in 0..300 {
        state = SandRipplesState::on_tick(state, &mut ctx);
        let frame = SandRipplesState::render_model(&state).tiles;
        let visible = frame.iter().filter(|tile| **tile).count();
        full_run = if visible == TILE_COUNT {
            full_run + 1
        } else {
            0
        };
        empty_run = if visible == 0 { empty_run + 1 } else { 0 };
        assert!(full_run <= 1);
        assert!(empty_run <= 1);
        assert!(
            state
                .trigger_types
                .iter()
                .filter(|trigger| **trigger == TileTriggerType::Activate)
                .count()
                <= TILE_COUNT / 2
        );
        final_frames.push(frame);
        if final_frames.len() > 16 {
            final_frames.remove(0);
        }
    }
    assert!(final_frames.windows(2).any(|window| window[0] != window[1]));
}
#[test]
fn a_deposit_raises_the_crest_to_the_sand_height_it_carried() {
    for (deposition, crest) in [(0, 0), (100, 200)] {
        let mut ctx = context();
        let s = SandRipplesState::init(json!({
            "sand": [200], "crest": [1], "windDir": "east",
            "windStrengthPct": 100, "erosionPct": 100, "depositionPct": deposition
        }))
        .unwrap();
        let s = SandRipplesState::on_tick(s, &mut ctx);
        assert_eq!(s.sand[..2], [150, 50]);
        assert_eq!(s.crest[1], crest);
    }
}

/// Wind Dir, which Shift Wind turns and no row shows, fits as the world reads it: a direction it
/// knows, anything else east.
#[test]
fn wind_dir_fits_as_the_world_reads_it() {
    let sand = crate::NativeBehavior::SandRipples;
    let fit = |value| sand.fit_action_setting("windDir", &value);
    assert_eq!(fit(json!("north")), Some(json!("north")));
    assert_eq!(fit(json!("up")), Some(json!("east")));
}

#[test]
fn a_higher_dune_plays_louder() {
    let mut sand = vec![0; 64];
    (sand[0], sand[1]) = (20, 60);
    let dunes = json!({ "sand": sand, "crest": vec![0; 64] });
    let model = SandRipplesState::render_model(&SandRipplesState::restore(dunes).unwrap());
    assert_eq!([0, 1].map(|x| model.tile_intensity(x, 0)), [68, 113]);
}
