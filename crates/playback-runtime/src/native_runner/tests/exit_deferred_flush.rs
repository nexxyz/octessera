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
    runner.schedule_deferred_menu_apply(key);
    assert!(runner.pending.pending_menu_apply.is_some());

    let messages = runner.flush_pending_deferred_work_now().unwrap();

    assert!(runner.pending.pending_menu_apply.is_none());
    assert_eq!(save_default_effects(&messages), 1);
    assert!(!runner.deferred_work_pending());
}

#[test]
fn a_menu_edit_waiting_behind_the_factory_load_is_applied_and_saved_at_exit() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.auto_save_default = true;
    runner.begin_factory_load();
    let key = "mixer.buses.0.slot1.type";
    assert!(runner.menu.focus_item_key(key));
    runner.menu.turn_key(key, 1);
    runner.schedule_deferred_menu_apply(key);

    let messages = runner.flush_pending_deferred_work_now().unwrap();

    assert!(runner.pending.pending_menu_apply.is_none());
    assert!(runner.pending.factory_load_due_at.is_none());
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
