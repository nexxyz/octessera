use crate::native_runner::{NativeRunner, NativeRunnerConfig};
use crate::{CoreRunner, HostMessage, RunnerMessage, RuntimeAudioCommand};
use serde_json::{json, Value};

fn input(runner: &mut NativeRunner, input: Value) -> Vec<RunnerMessage> {
    runner
        .send(HostMessage::DeviceInput {
            input,
            request_snapshot: None,
        })
        .unwrap()
}

fn bind_current_to_aux(runner: &mut NativeRunner, key: &str, shifted: bool) {
    assert!(runner.menu.focus_item_key(key));
    if shifted {
        let _ = input(runner, json!({ "type": "button_shift", "pressed": true }));
    }
    let _ = input(runner, json!({ "type": "button_fn", "pressed": true }));
    let _ = input(runner, json!({ "type": "encoder_press", "id": "aux1" }));
    let _ = input(runner, json!({ "type": "button_fn", "pressed": false }));
    if shifted {
        let _ = input(runner, json!({ "type": "button_shift", "pressed": false }));
    }
}

fn clear_aux_turn(runner: &mut NativeRunner, shifted: bool) {
    let key = if shifted {
        "shiftAux:0:turn.none"
    } else {
        "aux:0:turn.none"
    };
    assert!(runner.menu.focus_item_key(key));
    let _ = input(runner, json!({ "type": "encoder_press", "id": "main" }));
}

#[test]
fn device_menu_edits_dirty_only_their_domain_and_preserve_system_backups_policy() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let revision = runner.config_revision;
    assert!(runner.menu.focus_item_key("masterVolume"));
    let _ = input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    let audio = input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );
    let _ = input(
        &mut runner,
        json!({ "type": "encoder_press", "id": "main" }),
    );
    assert!(!runner.config_dirty);
    assert!(runner.dirty_revision.is_none());
    assert_eq!(
        runner.pending.system_persistence.dirty_revision,
        Some(revision + 1)
    );
    assert!(runner.pending.pending_autosave_payload_due_at.is_none());
    assert!(audio.iter().any(|message| matches!(message,
        RunnerMessage::AudioCommands { commands }
            if commands.iter().any(|command| matches!(command,
                RuntimeAudioCommand::SetMasterVolume { .. }
            ))
    )));

    let mut patch = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    assert!(patch.menu.focus_item_key("transport.bpm"));
    let _ = input(&mut patch, json!({ "type": "encoder_press", "id": "main" }));
    let _ = input(
        &mut patch,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );
    let _ = input(&mut patch, json!({ "type": "encoder_press", "id": "main" }));
    assert!(patch.config_dirty);
    assert_eq!(patch.dirty_revision, Some(patch.config_revision));
    assert!(patch.pending.system_persistence.dirty_revision.is_none());
    assert!(patch.fast_autosave_marks > 0);

    patch.test_hold_autosave();
    let due = patch.pending.pending_autosave_payload_due_at;
    assert!(patch.menu.focus_item_key("autoSaveDefault"));
    let previous_auto_save = patch.auto_save_default;
    let _ = input(&mut patch, json!({ "type": "encoder_press", "id": "main" }));
    let _ = input(
        &mut patch,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );
    let _ = input(&mut patch, json!({ "type": "encoder_press", "id": "main" }));
    assert_ne!(patch.auto_save_default, previous_auto_save);
    assert_eq!(patch.pending.pending_autosave_payload_due_at, due);
    assert!(patch.config_dirty);
    assert_eq!(
        patch.pending.system_persistence.dirty_revision,
        Some(patch.config_revision)
    );
}

#[test]
fn fn_aux_binds_no_system_setting_or_action_on_either_side() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    bind_current_to_aux(&mut runner, "transport.bpm", false);
    let bound = runner.aux_bindings.clone();
    for (key, shifted) in [
        ("system.info", false),
        ("masterVolume", false),
        ("displayBrightness", true),
        ("system.clearAll", true),
        ("midi.panic", true),
    ] {
        bind_current_to_aux(&mut runner, key, shifted);
        assert_eq!(
            runner
                .display
                .toast
                .as_ref()
                .map(|toast| toast.message.as_str()),
            Some("That setting can't be assigned."),
            "{key}"
        );
    }

    assert_eq!(runner.aux_bindings, bound);
    assert_eq!(
        runner.aux_bindings[0]
            .as_ref()
            .and_then(|binding| binding.turn_key.as_deref()),
        Some("transport.bpm")
    );
    assert!(runner.shift_aux_bindings[0].is_none());
    assert!(runner.pending.system_persistence.dirty_revision.is_none());
}

#[test]
fn aux_turn_moves_between_targets_and_clears_without_a_system_save() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for key in [
        "transport.bpm",
        "instruments.0.mixer.volume",
        "transport.bpm",
    ] {
        bind_current_to_aux(&mut runner, key, false);
        assert_eq!(
            runner.aux_bindings[0]
                .as_ref()
                .and_then(|binding| binding.turn_key.as_deref()),
            Some(key)
        );
    }
    clear_aux_turn(&mut runner, false);
    assert!(runner.aux_bindings[0].is_none());
    assert_eq!(
        runner
            .display
            .toast
            .as_ref()
            .map(|toast| toast.message.as_str()),
        Some("Trn-1: Cleared")
    );
    assert!(runner.config_dirty);
    assert!(runner.pending.system_persistence.dirty_revision.is_none());
}
