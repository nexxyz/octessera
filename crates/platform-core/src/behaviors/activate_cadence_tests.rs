use super::activate_cadence_table::{Expect, CADENCE};
use super::{get_native_behavior, list_native_behavior_ids, step_events, NativeBehavior};
use crate::behavior::{BehaviorContext, HeardForm};
use crate::behavior_random::LayerRandom;
use crate::TileTriggerKind;
use serde_json::Value;

/// Activate ticks of one default-init run, as a layer that does not scan plays them.
fn activate_ticks(behavior: NativeBehavior, salt: u64, ticks: usize) -> Vec<usize> {
    LayerRandom::new(Some(salt)).scope(|| {
        let mut context = BehaviorContext {
            heard: behavior.hears().map(HeardForm::silence).unwrap_or_default(),
            ..BehaviorContext::new()
        };
        let mut state = behavior.init(Value::Null).unwrap();
        let mut previous = behavior.render_model(&state).unwrap();
        let mut activates = Vec::new();
        for tick in 1..=ticks {
            state = behavior.on_tick(state, &mut context).unwrap();
            let next = behavior.render_model(&state).unwrap();
            if step_events(&previous.tiles, &next, None, behavior.lit_tile())
                .iter()
                .any(|(_, kind)| *kind == TileTriggerKind::Activate)
            {
                activates.push(tick);
            }
            previous = next;
        }
        activates
    })
}

fn longest_gap(activates: &[usize], ticks: usize) -> usize {
    let mut last = 0;
    let mut longest = 0;
    for tick in activates.iter().copied().chain([ticks + 1]) {
        longest = longest.max(tick - last);
        last = tick;
    }
    longest
}

fn check_cadence(salts: u64, ticks: usize) {
    let ids = list_native_behavior_ids();
    assert_eq!(CADENCE.len(), ids.len());
    for id in ids {
        assert!(
            CADENCE.iter().any(|row| row.id == *id),
            "{id} has no cadence row"
        );
    }
    for row in CADENCE {
        let behavior = get_native_behavior(row.id).unwrap();
        for salt in 0..salts {
            let activates = activate_ticks(behavior, salt, ticks);
            match row.expect {
                Expect::Within(window) => {
                    let gap = longest_gap(&activates, ticks);
                    assert!(
                        gap <= window,
                        "{} salt {salt}: {gap} ticks without an Activate, expected at most {window} ({})",
                        row.id,
                        row.why
                    );
                }
                Expect::Silent => assert!(
                    activates.is_empty(),
                    "{} salt {salt}: activated at ticks {activates:?} ({})",
                    row.id,
                    row.why
                ),
            }
        }
    }
}

#[test]
fn default_behaviors_keep_their_activate_cadence() {
    check_cadence(16, 1000);
}

/// The sweep the windows come from; run it with `--ignored --release` after behavior changes.
#[test]
#[ignore = "heavy sweep, run with --release"]
fn default_behaviors_keep_their_activate_cadence_heavy_sweep() {
    check_cadence(200, 3000);
}

/// An Ink scheduled drop lands on a tile dark since the tick began, so it always sounds: this
/// salt's drops once hit tiles whose notes still sounded and left 48 ticks without an Activate.
#[test]
fn ink_scheduled_drops_always_sound() {
    let behavior = get_native_behavior("ink").unwrap();
    let salt = 21_u64.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let ticks = 3000;
    assert!(longest_gap(&activate_ticks(behavior, salt, ticks), ticks) <= 32);
}

/// A Wave scheduled impulse strikes a tile dark since the tick began, so it always sounds: this
/// salt's impulses once hit tiles whose notes still sounded and left 14 ticks without an Activate.
#[test]
fn wave_scheduled_impulses_always_sound() {
    let behavior = get_native_behavior("wave").unwrap();
    let salt = 106_u64.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let ticks = 3000;
    assert!(longest_gap(&activate_ticks(behavior, salt, ticks), ticks) <= 4);
}

/// A Reaction-Diffusion scheduled splash lands on a tile dark since the tick began, so it always
/// sounds: this salt's splash once hit a tile the step had just dimmed, which kept its note and
/// left 16 ticks without an Activate.
#[test]
fn reaction_diffusion_scheduled_splashes_always_sound() {
    let behavior = get_native_behavior("reaction_diffusion").unwrap();
    let salt = 32_u64.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let ticks = 1200;
    assert!(longest_gap(&activate_ticks(behavior, salt, ticks), ticks) <= 8);
}
