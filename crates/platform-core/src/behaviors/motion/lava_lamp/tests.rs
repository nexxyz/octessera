use super::*;
use crate::behavior::{BehaviorActionInput, BehaviorContext, DeviceInput, TileTriggerType};
use serde_json::json;
fn ctx() -> BehaviorContext {
    BehaviorContext::new()
}
#[test]
fn menu_serialize_restore() {
    let m = LavaLampState::config_menu();
    assert_eq!(m[0].key, "blobCount");
    assert_eq!(m[5].key, "resetBlobs");
    let s=LavaLampState::init(json!({"x":[999],"vx":[-99],"radius":[99],"activeCount":99,"blobCount":99,"viscosityPct":200,"heatTicks":9,"lastMergeCount":1})).unwrap();
    assert_eq!(s.x.len(), 8);
    assert_eq!(s.radius[0], 40);
    assert_eq!(s.vx[0], -12);
    assert_eq!(s.active_count, 8);
    assert_eq!(s.heat_ticks, 0);
    assert_eq!(s.last_merge_count, 0);
    assert!(s
        .trigger_types
        .iter()
        .all(|t| *t != TileTriggerType::Activate));
    let v = LavaLampState::save(&s).unwrap();
    assert!(v.get("triggerTypes").is_none());
    assert!(v.get("tickCounter").is_none());
    assert!(v.get("heatTicks").is_none());
    assert!(v.get("lastMergeCount").is_none());
    assert_eq!(
        LavaLampState::save(&LavaLampState::restore(v.clone()).unwrap()).unwrap(),
        v
    )
}

#[test]
fn init_uses_tuned_defaults() {
    let s = LavaLampState::init(json!({})).unwrap();
    assert_eq!(s.viscosity_pct, 30);
    assert_eq!(s.heat_pct, 45);
}
#[test]
fn input_actions() {
    let mut c = ctx();
    let s = LavaLampState::init(json!({"activeCount":1,"blobCount":4,"x":[0],"y":[0]})).unwrap();
    let h = LavaLampState::on_input(
        s,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "heatLamp".into(),
        }),
        &mut c,
    );
    assert_eq!(h.heat_ticks, 1);
    let r = LavaLampState::on_input(
        h,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "resetBlobs".into(),
        }),
        &mut c,
    );
    assert_eq!(r.active_count, 4);
    assert_eq!(r.trigger_types[grid_index(2, 1)], TileTriggerType::Activate);
    let r2 = LavaLampState::on_input(
        r.clone(),
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "resetBlobs".into(),
        }),
        &mut c,
    );
    assert_eq!(r2.trigger_types[grid_index(2, 1)], TileTriggerType::Stable);
    let p = LavaLampState::on_input(r, DeviceInput::GridPress { x: 0, y: 0 }, &mut c);
    assert!(p.trigger_types[grid_index(0, 0)] != TileTriggerType::None)
}

#[test]
fn grid_press_at_blob_cap_replaces_nearest_blob() {
    let mut c = ctx();
    let s = LavaLampState::init(json!({
        "activeCount": 8,
        "blobCount": 8,
        "x": [8, 24, 40, 56, 72, 88, 104, 120],
        "y": [8, 24, 40, 56, 72, 88, 104, 120],
        "radius": [18, 18, 18, 18, 18, 18, 18, 18]
    }))
    .unwrap();
    let pressed = LavaLampState::on_input(s, DeviceInput::GridPress { x: 7, y: 7 }, &mut c);

    assert_eq!(pressed.active_count, 8);
    assert_eq!(pressed.blob_count, 8);
    assert_eq!(pressed.x[7], 120);
    assert_eq!(pressed.y[7], 120);
    assert_eq!(pressed.vx[7], 0);
    assert_eq!(pressed.vy[7], 0);
    assert_eq!(pressed.x[0], 8);
}

#[test]
fn reset_normalizes_inactive_tail_and_updates_visible_triggers() {
    let mut c = ctx();
    let s = LavaLampState::init(json!({
        "activeCount": 8,
        "blobCount": 8,
        "x": [8,24,40,56,72,88,104,120],
        "y": [120,104,88,72,56,40,24,8],
        "vx": [12,12,12,12,12,12,12,12],
        "vy": [-12,-12,-12,-12,-12,-12,-12,-12],
        "radius": [40,40,40,40,40,40,40,40]
    }))
    .unwrap();

    let reset = LavaLampState::on_input(
        s,
        DeviceInput::BehaviorAction(BehaviorActionInput {
            action_type: "resetBlobs".into(),
        }),
        &mut c,
    );

    assert_eq!(reset.active_count, 8);
    assert_eq!(reset.blob_count, 8);
    assert_eq!(&reset.x[4..], &[88, 8, 56, 104]);
    assert_eq!(&reset.y[4..], &[8, 8, 8, 8]);
    assert_eq!(&reset.vx[4..], &[0, 0, 0, 0]);
    assert_eq!(&reset.vy[4..], &[1, 1, 1, 1]);
    assert_eq!(&reset.radius[4..], &[18, 18, 18, 18]);
    assert!(reset.trigger_types.contains(&TileTriggerType::Activate));
    assert!(reset.trigger_types.contains(&TileTriggerType::Deactivate));
}

#[test]
fn reset_keeps_blob_count() {
    for count in 1..=8u8 {
        let s = LavaLampState::init(json!({ "blobCount": count })).unwrap();
        let reset = LavaLampState::on_input(
            s,
            DeviceInput::BehaviorAction(BehaviorActionInput {
                action_type: "resetBlobs".into(),
            }),
            &mut ctx(),
        );
        assert_eq!((reset.active_count, reset.blob_count), (count, count));
    }
}

#[test]
fn boundary_velocity_reflects_on_both_axes() {
    let mut c = ctx();
    let s = LavaLampState::init(json!({
        "activeCount": 1,
        "blobCount": 1,
        "x": [0],
        "y": [127],
        "vx": [-12],
        "vy": [12],
        "viscosityPct": 0,
        "heatPct": 0,
        "mergePct": 0
    }))
    .unwrap();
    let ticked = LavaLampState::on_tick(s, &mut c);

    assert!((0..=16).contains(&ticked.x[0]));
    assert!((MAX_POS - 16..=MAX_POS).contains(&ticked.y[0]));
    assert!(ticked.vx[0] > 0);
}

#[test]
fn tick_merge_split_reflect() {
    let mut c = ctx();
    let s = LavaLampState::init(
        json!({"activeCount":1,"blobCount":1,"x":[0],"y":[0],"vx":[-12],"vy":[-12],"heatPct":100}),
    )
    .unwrap();
    let t = LavaLampState::on_tick(s, &mut c);
    assert!(t.x[0] >= 0 && t.y[0] >= 0);
    let s=LavaLampState::init(json!({"activeCount":2,"blobCount":2,"x":[32,34],"y":[32,34],"radius":[24,24],"mergePct":100})).unwrap();
    let t = LavaLampState::on_tick(s, &mut c);
    assert_eq!(t.active_count, 1);
    assert_eq!(t.last_merge_count, 1);
    let v = LavaLampState::save(&t).unwrap();
    assert_eq!(
        LavaLampState::save(&LavaLampState::restore(v.clone()).unwrap()).unwrap(),
        v
    );
    let s = LavaLampState::init(json!({"activeCount":1,"blobCount":1,"radius":[40],"heatPct":100}))
        .unwrap();
    let t = LavaLampState::on_tick(s, &mut c);
    assert!(t.active_count >= 1);
}

#[test]
fn default_self_sustains_with_bounded_forced_activity() {
    let mut c = ctx();
    let mut state = LavaLampState::init(json!({})).unwrap();
    let mut previous = LavaLampState::render_model(&state).tiles;
    let mut terminal_same = 1usize;
    let mut final_frames = Vec::new();
    for _ in 0..300 {
        state = LavaLampState::on_tick(state, &mut c);
        let frame = LavaLampState::render_model(&state).tiles;
        terminal_same = if frame == previous {
            terminal_same + 1
        } else {
            1
        };
        assert!(
            state
                .trigger_types
                .iter()
                .filter(|trigger| **trigger == TileTriggerType::Activate)
                .count()
                <= 16
        );
        final_frames.push(frame.clone());
        if final_frames.len() > 16 {
            final_frames.remove(0);
        }
        previous = frame;
    }
    assert!(terminal_same <= 2);
    assert!(final_frames.windows(2).any(|window| window[0] != window[1]));
}

#[test]
fn heat_lifts_a_blob_off_the_floor_and_the_top_cools_it_back_down() {
    let mut ctx = BehaviorContext::new();
    let mut s = LavaLampState::init(json!({
        "activeCount": 1, "blobCount": 1, "x": [64], "y": [0], "vx": [0], "vy": [0],
        "heatPct": 100, "viscosityPct": 0, "mergePct": 0
    }))
    .unwrap();
    let mut highest = 0;
    let mut sank = false;
    for _ in 0..80 {
        s = LavaLampState::on_tick(s, &mut ctx);
        highest = highest.max(s.y[0]);
        sank |= highest > MAX_POS * 2 / 3 && s.vy[0] < 0;
    }
    assert!(highest > MAX_POS * 2 / 3, "{highest}");
    assert!(sank);

    let cold = LavaLampState::init(json!({
        "activeCount": 1, "blobCount": 1, "x": [64], "y": [0], "vx": [0], "vy": [0],
        "heatPct": 0, "viscosityPct": 50, "mergePct": 0
    }))
    .unwrap();
    let cold = (0..20).fold(cold, |s, _| LavaLampState::on_tick(s, &mut ctx));
    assert!(cold.y[0] < MAX_POS / 3, "{}", cold.y[0]);
}

#[test]
fn blob_count_above_four_starts_the_extra_blobs_rising_apart_along_the_bottom() {
    let s = LavaLampState::init(json!({"blobCount": 8})).unwrap();
    assert_eq!(s.active_count, 8);
    let spots: std::collections::HashSet<_> = (0..8).map(|i| (s.x[i], s.y[i])).collect();
    assert_eq!(spots.len(), 8);
    for i in 4..8 {
        assert_eq!(s.y[i], 8);
        assert_eq!(s.vy[i], 1);
    }
}

#[test]
fn presses_add_blobs_up_to_blob_count_then_move_the_nearest() {
    let mut s = LavaLampState::init(json!({ "blobCount": 5 })).unwrap();
    s.active_count = 4;
    let added = LavaLampState::on_input(s, DeviceInput::GridPress { x: 0, y: 7 }, &mut ctx());
    assert_eq!((added.active_count, added.blob_count), (5, 5));
    let moved = LavaLampState::on_input(added, DeviceInput::GridPress { x: 7, y: 0 }, &mut ctx());
    assert_eq!((moved.active_count, moved.blob_count), (5, 5));
    assert!((0..5).any(|i| (moved.x[i], moved.y[i]) == (7 * 16 + 8, 8)));
}

#[test]
fn a_blob_count_set_while_stopped_survives_a_save_and_load() {
    let mut s = LavaLampState::init(json!({})).unwrap();
    assert_eq!(s.active_count, 4);
    LavaLampState::set_setting(&mut s, "blobCount", &json!(7));
    let saved = serde_json::to_value(&s).unwrap();
    let restored = LavaLampState::restore(saved).unwrap();
    let stepped = LavaLampState::on_tick(restored, &mut ctx());
    assert_eq!((stepped.active_count, stepped.blob_count), (7, 7));
}
