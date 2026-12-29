use super::*;

fn save_default_effects(messages: &[RunnerMessage]) -> usize {
    messages
        .iter()
        .map(|message| match message {
            RunnerMessage::PlatformEffects { effects } => effects
                .iter()
                .filter(|effect| matches!(effect, RuntimePlatformEffect::StoreSaveDefault { .. }))
                .count(),
            _ => 0,
        })
        .sum()
}

#[test]
fn an_fx_type_edit_followed_at_once_by_exit_still_writes_the_default_save() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.auto_save_default = true;
    let key = "mixer.buses.0.slot1.type";
    assert!(runner.menu.focus_item_key(key));
    runner.menu.turn_key(key, 1);
    runner.apply_or_schedule_menu_key(key).unwrap();

    let messages = runner.flush_pending_deferred_work_now().unwrap();

    assert_eq!(save_default_effects(&messages), 1);
    assert!(!runner.deferred_work_pending());
}

#[test]
fn a_factory_load_followed_at_once_by_exit_is_built_and_saved() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.auto_save_default = true;
    assert!(runner.menu.focus_item_key("factory.load"));
    device_input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    confirm_current_dialog(&mut runner);
    assert!(runner.pending.factory_load_due_at.is_some());
    assert_ne!(runner.layers[1].behavior_id, "sequencer");

    let messages = runner.flush_pending_deferred_work_now().unwrap();

    assert!(!runner.deferred_work_pending());
    assert_eq!(runner.layers[1].behavior_id, "sequencer");
    let saved = messages.iter().rev().find_map(|message| match message {
        RunnerMessage::PlatformEffects { effects } => {
            effects.iter().find_map(|effect| match effect {
                RuntimePlatformEffect::StoreSaveDefault { payload, .. } => Some(payload),
                _ => None,
            })
        }
        _ => None,
    });
    assert_eq!(saved, Some(&runner.patch_payload().unwrap()));
    assert_eq!(save_default_effects(&messages), 1);
}

#[test]
fn a_preset_load_cancels_a_pending_factory_load() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.begin_factory_load();
    assert!(runner.pending.factory_load_due_at.is_some());

    runner
        .apply_patch_payload_preserving_device(patch_with(
            &runner,
            json!({
                "runtimeConfig": { "activeBehavior": "sequencer" }
            }),
        ))
        .unwrap();

    assert!(runner.pending.factory_load_due_at.is_none());
}
