use super::*;
use crate::behavior::{BehaviorActionInput, BehaviorContext, DeviceInput, TileTriggerType};
use serde_json::json;

fn context() -> BehaviorContext {
    BehaviorContext::new()
}

#[test]
fn menu_normalize_serialize_and_restore_quiet() {
    let menu = IsingState::config_menu();
    assert_eq!(menu[0].key, "temperaturePct");
    assert_eq!(menu[1].key, "fieldStrengthPct");
    assert_eq!(menu[2].key, "noisePct");
    assert_eq!(menu[3].key, "heatPulse");
    assert_eq!(menu[4].key, "flipField");
    assert_eq!(menu[5].key, "randomizeSpins");
    let state = IsingState::init(json!({"spins":[-2,0,"bad"],"fieldSign":-9,"temperaturePct":200}))
        .unwrap();
    assert_eq!(state.spins.len(), TILE_COUNT);
    assert_eq!(state.spins[0], -1);
    assert_eq!(state.spins[1], 1);
    assert_eq!(state.field_sign, -1);
    assert_eq!(state.temperature_pct, 100);
    assert!(state
        .trigger_types
        .iter()
        .all(|t| *t != TileTriggerType::Activate));
    let value = IsingState::save(&state).unwrap();
    assert!(value.get("triggerTypes").is_none());
    assert!(value.get("heatTicks").is_none());
    assert!(value.get("tickCounter").is_none());
    let restored = IsingState::restore(value.clone()).unwrap();
    assert_eq!(IsingState::save(&restored).unwrap(), value);
}

#[test]
fn grid_press_and_actions_follow_trigger_contract() {
    crate::behavior_random::LayerRandom::new(Some(1)).scope(|| {
        let mut ctx = context();
        let state = IsingState::init(json!({"spins":[-1],"noisePct":0})).unwrap();
        let pressed = IsingState::on_input(state, DeviceInput::GridPress { x: 0, y: 0 }, &mut ctx);
        assert_eq!(pressed.spins[grid_index(0, 0)], 1);
        assert_eq!(
            pressed.trigger_types[grid_index(0, 0)],
            TileTriggerType::Activate
        );
        let heated = IsingState::on_input(
            pressed.clone(),
            DeviceInput::BehaviorAction(BehaviorActionInput {
                action_type: "heatPulse".into(),
            }),
            &mut ctx,
        );
        assert_eq!(heated.heat_ticks, 1);
        assert_eq!(
            heated.trigger_types[grid_index(0, 0)],
            TileTriggerType::Stable
        );
        let flipped = IsingState::on_input(
            heated.clone(),
            DeviceInput::BehaviorAction(BehaviorActionInput {
                action_type: "flipField".into(),
            }),
            &mut ctx,
        );
        assert_eq!(flipped.field_sign, -1);
        assert_eq!(
            flipped.trigger_types[grid_index(0, 0)],
            TileTriggerType::Stable
        );
        let randomized = IsingState::on_input(
            flipped,
            DeviceInput::BehaviorAction(BehaviorActionInput {
                action_type: "randomizeSpins".into(),
            }),
            &mut ctx,
        );
        let again = IsingState::on_input(
            heated,
            DeviceInput::BehaviorAction(BehaviorActionInput {
                action_type: "flipField".into(),
            }),
            &mut ctx,
        );
        let again = IsingState::on_input(
            again,
            DeviceInput::BehaviorAction(BehaviorActionInput {
                action_type: "randomizeSpins".into(),
            }),
            &mut ctx,
        );
        assert_ne!(randomized.spins, again.spins);
        let positives = randomized.spins.iter().filter(|spin| **spin > 0).count();
        assert!((8..56).contains(&positives), "{positives}");
    });
}

#[test]
fn tick_uses_neighbors_field_heat_and_clipped_edges() {
    crate::behavior_random::LayerRandom::new(Some(1)).scope(|| {
        let mut ctx = context();
        let mut spins = vec![-1; TILE_COUNT];
        spins[grid_index(1, 0)] = 1;
        spins[grid_index(0, 1)] = 1;
        let state = IsingState::init(
            json!({"spins":spins,"temperaturePct":0,"noisePct":0,"fieldStrengthPct":0}),
        )
        .unwrap();
        let ticked = IsingState::on_tick(state, &mut ctx);
        assert_eq!(ticked.spins[grid_index(0, 0)], 1);
        assert_eq!(
            ticked.trigger_types[grid_index(0, 0)],
            TileTriggerType::Activate
        );
        let mut split = vec![-1; TILE_COUNT];
        split[grid_index(1, 0)] = 1;
        for (field, flipped) in [(0, -1), (100, 1)] {
            let state = IsingState::init(json!({
                "spins": split, "fieldStrengthPct": field, "temperaturePct": 0, "noisePct": 0
            }))
            .unwrap();
            let ticked = IsingState::on_tick(state, &mut ctx);
            assert_eq!(ticked.spins[grid_index(0, 0)], flipped, "field {field}");
        }
        let state = IsingState::init(
        json!({"spins":[1],"noisePct":100,"fieldStrengthPct":0,"temperaturePct":100,"heatTicks":1}),
    )
    .unwrap();
        assert_eq!(state.heat_ticks, 0);
        let state = IsingState::on_input(
            state,
            DeviceInput::BehaviorAction(BehaviorActionInput {
                action_type: "heatPulse".into(),
            }),
            &mut ctx,
        );
        let ticked = IsingState::on_tick(state, &mut ctx);
        assert_eq!(ticked.heat_ticks, 0);
        assert_eq!(
            ticked.trigger_types[grid_index(0, 0)],
            TileTriggerType::Deactivate
        );
    });
}

#[test]
fn flip_odds_follow_metropolis_in_whole_units() {
    let half = 1u32 << 31;
    assert_eq!(flip_threshold(-1, 0), u32::MAX);
    assert_eq!(flip_threshold(5, 0), 0);
    assert_eq!(flip_threshold(0, 100), half);
    let e_to_minus_one = f64::from(flip_threshold(400, 400)) / 4_294_967_296.0;
    assert!(
        (e_to_minus_one - (-1.0f64).exp()).abs() < 1e-4,
        "{e_to_minus_one}"
    );
    assert_eq!(flip_threshold(1_000_000, 1), 0);
}

/// Field Sign, which Flip Field turns and no row shows, fits as the world reads it back; a key
/// that is no action setting fits nothing.
#[test]
fn field_sign_fits_as_the_world_reads_it() {
    let ising = crate::NativeBehavior::Ising;
    assert_eq!(
        ising.fit_action_setting("fieldSign", &json!(-9)),
        Some(json!(-1))
    );
    assert_eq!(
        ising.fit_action_setting("fieldSign", &json!(1)),
        Some(json!(1))
    );
    assert_eq!(ising.fit_action_setting("temperaturePct", &json!(50)), None);
}
