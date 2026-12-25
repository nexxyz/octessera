use super::*;

const ALWAYS_KEY: &str = "layers.0.link.alwaysNoteOff";

fn held_keys_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig {
        behavior_id: "keys".into(),
        ..NativeRunnerConfig::default()
    })
    .unwrap();
    runner.transport.transport = RuntimeTransportState::Playing;
    let mut instrument = NativeInstrumentSlot::new(0);
    instrument.note_behavior = NoteBehavior::Hold;
    runner.instruments[0] = instrument;
    runner
}

fn edit_menu_key(runner: &mut NativeRunner, key: &str, apply: impl FnOnce(&mut NativeMenuModel)) {
    runner.rebuild_menu();
    apply(&mut runner.menu);
    runner.apply_or_schedule_menu_key(key).unwrap();
}

fn gate_layer(runner: &mut NativeRunner, mode: TriggerProbabilityMode) {
    let key = "layers.0.link.triggerProbabilityMode";
    edit_menu_key(runner, key, |menu| {
        assert!(menu.set_enum_value_for_key(key, mode.wire_name()), "{key}");
    });
    assert_eq!(runner.layers[0].link.trigger_probability_mode, mode);
}

fn note_ons(messages: &[RunnerMessage]) -> usize {
    routed_events(messages, false)
        .iter()
        .filter(|event| matches!(event, MusicalEvent::NoteOn { .. }))
        .count()
}

fn note_offs(messages: &[RunnerMessage]) -> usize {
    routed_events(messages, false)
        .iter()
        .filter(|event| matches!(event, MusicalEvent::NoteOff { .. }))
        .count()
}

fn press(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": "grid_press", "x": 2, "y": 3 }))
}

fn release(runner: &mut NativeRunner) -> Vec<RunnerMessage> {
    device_input(runner, json!({ "type": "grid_release", "x": 2, "y": 3 }))
}

#[test]
pub(crate) fn gating_a_held_key_to_zero_releases_it_and_fingers_still_play() {
    let mut runner = held_keys_runner();
    assert!(runner.layers[0].link.always_note_off);
    assert_eq!(note_ons(&press(&mut runner)), 1);
    gate_layer(&mut runner, TriggerProbabilityMode::Zero);
    assert_eq!(runner.pending_note_offs.audio.len(), 1);

    assert_eq!(
        note_offs(&release(&mut runner)),
        1,
        "the gate's release only, no second note-off from the key"
    );
    assert_eq!(runner.held_keys.held_count(), 0);
    assert_eq!(
        note_ons(&press(&mut runner)),
        1,
        "a finger plays through the gate"
    );
    release(&mut runner);
    gate_layer(&mut runner, TriggerProbabilityMode::Full);
    assert_eq!(note_ons(&press(&mut runner)), 1);
}

#[test]
pub(crate) fn rolling_note_offs_lets_the_gate_swallow_the_key_release_after_the_gate_drain() {
    let mut runner = held_keys_runner();
    edit_menu_key(&mut runner, ALWAYS_KEY, |menu| {
        assert!(menu.set_bool_value_for_key(ALWAYS_KEY, false));
    });
    assert!(!runner.layers[0].link.always_note_off);
    assert_eq!(note_ons(&press(&mut runner)), 1);
    gate_layer(&mut runner, TriggerProbabilityMode::Zero);
    assert_eq!(runner.pending_note_offs.audio.len(), 1);

    assert_eq!(
        note_offs(&release(&mut runner)),
        1,
        "only the gate's own release; the key's note-off is swallowed"
    );
}

/// A quantized key held on instrument 1 in `behavior`, its Note Off at `cut`, whose tile the map
/// then drops, with Always Note Off as `always`.
fn held_key_on_a_dropped_tile(behavior: NoteBehavior, always: bool) -> NativeRunner {
    let mut runner = super::substep_delay::quantized_keys();
    runner.instruments[0].note_behavior = behavior;
    runner.instruments[0].note_off_cuts = true;
    if !always {
        edit_menu_key(&mut runner, ALWAYS_KEY, |menu| {
            assert!(menu.set_bool_value_for_key(ALWAYS_KEY, false));
        });
    }
    gate_layer(&mut runner, TriggerProbabilityMode::Custom);
    press(&mut runner);
    assert_eq!(note_ons(&internal_pulses(&mut runner, 12)), 1);
    runner.layers[0].trigger_probability_map[3 * GRID_WIDTH + 2] = TileProbability::Zero;
    runner
}

/// A step's note-off passes the map while Always Note Off is on and rolls like any trigger while
/// it is off, whether its instrument holds the key or strikes it.
#[test]
pub(crate) fn a_step_note_off_rolls_only_with_always_note_off_off_on_any_instrument() {
    for behavior in [NoteBehavior::Hold, NoteBehavior::Oneshot] {
        for (always, released) in [(true, 1), (false, 0)] {
            let mut runner = held_key_on_a_dropped_tile(behavior, always);
            release(&mut runner);
            let step = internal_pulses(&mut runner, 12);
            assert_eq!(note_offs(&step), released, "{behavior:?}, always {always}");
        }
    }
}

/// A Hold note whose note-off the dice dropped sounds on until Stop, Panic, the layer's gate, a
/// new behavior or a patch load ends it.
#[test]
pub(crate) fn a_note_left_hanging_ends_with_stop_panic_the_gate_a_behavior_or_a_patch() {
    type End = fn(&mut NativeRunner);
    let ends: [(&str, End); 5] = [
        ("stop", |runner| {
            for (button, pressed) in [
                ("button_shift", true),
                ("button_s", true),
                ("button_s", false),
                ("button_shift", false),
            ] {
                device_input(runner, json!({ "type": button, "pressed": pressed }));
            }
            assert_eq!(runner.transport.transport, RuntimeTransportState::Stopped);
        }),
        ("panic", |runner| {
            runner
                .execute_platform_action(crate::native_menu::PlatformAction::MidiPanic)
                .unwrap();
        }),
        ("gate", |runner| {
            gate_layer(runner, TriggerProbabilityMode::Zero);
        }),
        ("behavior", |runner| {
            runner.select_layer_behavior(0, "life").unwrap();
        }),
        ("patch", |runner| {
            let patch = split_system_patch_documents(&runner.config_payload())
                .unwrap()
                .patch;
            runner
                .apply_store_result(RuntimeStoreResult::LoadDefaultResult {
                    payload: Some(patch),
                })
                .unwrap();
        }),
    ];
    for (name, end) in ends {
        let mut runner = held_key_on_a_dropped_tile(NoteBehavior::Hold, false);
        release(&mut runner);
        internal_pulses(&mut runner, 48);
        assert_eq!(runner.held_keys.held_count(), 1, "{name}: the note hangs");
        end(&mut runner);
        assert_eq!(runner.held_keys.held_count(), 0, "{name}");
    }
}
