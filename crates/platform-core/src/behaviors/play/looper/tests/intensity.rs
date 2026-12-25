//! How hard each recorded press plays: a key's own velocity, a pad's default, per press, through
//! the replay, a merged step, a skipped press, Length, punch, Clear Loop and the save.

use super::*;

const TILE: usize = 18;

fn looper(length_steps: usize) -> LooperState {
    LooperState::init(serde_json::json!({ "mode": "overdub", "lengthSteps": length_steps }))
        .unwrap()
}

fn key(state: &mut LooperState, press: Option<u8>, phase: StepPhase) {
    record_outside_tile(state, TILE, press, phase);
}

/// The intensities the next `steps` steps strike `TILE` at, None where they do not.
fn strikes(state: &mut LooperState, steps: usize) -> Vec<Option<u8>> {
    (0..steps)
        .map(|_| {
            *state = LooperState::on_tick(state.clone(), &mut context());
            let model = LooperState::render_model(state);
            (state.trigger_types[TILE] == TileTriggerType::Activate)
                .then(|| model.tile_intensity(TILE % GRID_WIDTH, TILE / GRID_WIDTH))
        })
        .collect()
}

fn act(state: LooperState, action: &str) -> LooperState {
    let action = crate::behavior::BehaviorActionInput {
        action_type: action.into(),
    };
    LooperState::on_input(state, DeviceInput::BehaviorAction(action), &mut context())
}

/// Two keys and a pad on one tile, overdubbed on steps 0, 2 and 4: each replays at its own.
fn three_presses() -> LooperState {
    let mut state = looper(6);
    for press in [Some(40), Some(120), None] {
        let (x, y) = (TILE % GRID_WIDTH, TILE / GRID_WIDTH);
        if press.is_some() {
            key(&mut state, press, StepPhase::Stopped);
            key(&mut state, None, StepPhase::Stopped);
        } else {
            for input in [
                DeviceInput::GridPress { x, y },
                DeviceInput::GridRelease { x, y },
            ] {
                state = LooperState::on_input(state, input, &mut context());
            }
        }
        strikes(&mut state, 2);
    }
    state
}

const THREE: [Option<u8>; 6] = [Some(40), None, Some(120), None, Some(96), None];

#[test]
fn each_press_replays_at_the_intensity_it_was_played_at() {
    let mut state = three_presses();
    assert_eq!(strikes(&mut state, 6), THREE);
    assert_eq!(strikes(&mut state, 6), THREE);
}

/// Presses of one tile on one step strike once, at the loudest, whatever their order.
#[test]
fn presses_merged_on_one_step_replay_at_the_loudest() {
    for (first, second) in [(40, 100), (100, 40)] {
        let mut state = looper(2);
        for press in [first, second] {
            key(&mut state, Some(press), StepPhase::Stopped);
        }
        for _ in 0..2 {
            key(&mut state, None, StepPhase::Stopped);
        }
        assert_eq!(strikes(&mut state, 1), [Some(100)]);
    }
}

/// A key that sounded live ahead of its step skips there once itself, not the softer press an
/// earlier pass left on that step.
#[test]
fn a_press_ahead_skips_itself_and_the_steps_older_press_plays_at_its_own_intensity() {
    let mut state = looper(2);
    strikes(&mut state, 1);
    key(&mut state, Some(40), StepPhase::Stopped);
    key(&mut state, None, StepPhase::Stopped);
    strikes(&mut state, 2);
    key(&mut state, Some(100), StepPhase::SecondHalf);
    key(&mut state, None, StepPhase::SecondHalf);
    assert_eq!(strikes(&mut state, 3), [Some(40), None, Some(100)]);
}

#[test]
fn length_and_punching_keep_each_presss_intensity_and_clear_loop_drops_it() {
    let mut state = three_presses();
    set_length(&mut state, 2);
    assert_eq!(strikes(&mut state, 2), [Some(40), None]);
    set_length(&mut state, 6);
    LooperState::reset_transport_phase(&mut state);
    assert_eq!(strikes(&mut state, 6), THREE);

    let mut state = looper(4);
    key(&mut state, Some(30), StepPhase::Stopped);
    strikes(&mut state, 1);
    state = act(state, "toggleMode");
    key(&mut state, None, StepPhase::Stopped);
    strikes(&mut state, 3);
    assert_eq!(strikes(&mut state, 4), [Some(30), None, None, None]);
    state = act(state, "toggleMode");
    state = act(state, "clearLoop");
    assert!(state.steps.iter().all(Vec::is_empty));
    let (x, y) = (TILE % GRID_WIDTH, TILE / GRID_WIDTH);
    state = LooperState::on_input(state, DeviceInput::GridPress { x, y }, &mut context());
    state = LooperState::on_input(state, DeviceInput::GridRelease { x, y }, &mut context());
    assert_eq!(strikes(&mut state, 1), [Some(96)]);
}

/// A save names an intensity only for a press played at another than the default, and a loop
/// saved before presses had one replays as it did.
#[test]
fn a_save_keeps_each_intensity_and_leaves_the_default_out() {
    let saved = LooperState::save(&three_presses()).unwrap();
    assert_eq!(
        saved["steps"],
        serde_json::json!([
            [{ "tile": TILE, "kind": "press", "intensity": 40 }],
            [{ "tile": TILE, "kind": "release" }],
            [{ "tile": TILE, "kind": "press", "intensity": 120 }],
            [{ "tile": TILE, "kind": "release" }],
            [{ "tile": TILE, "kind": "press" }],
            [{ "tile": TILE, "kind": "release" }],
        ])
    );
    let mut state = LooperState::restore(saved.clone()).unwrap();
    assert_eq!(LooperState::save(&state).unwrap(), saved);
    assert_eq!(strikes(&mut state, 6), THREE);

    for (intensity, plays) in [
        (serde_json::json!(200), 127),
        (serde_json::json!(300), 127),
        (serde_json::json!(-1), 0),
        (serde_json::json!(40.5), 96),
        (serde_json::json!("loud"), 96),
        (serde_json::json!(null), 96),
    ] {
        let mut edited = saved.clone();
        edited["steps"][0][0]["intensity"] = intensity.clone();
        let mut state = LooperState::restore(edited).unwrap();
        assert_eq!(strikes(&mut state, 1), [Some(plays)], "{intensity}");
    }
}
