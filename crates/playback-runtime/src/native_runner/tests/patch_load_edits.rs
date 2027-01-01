//! Knobs turned while a loaded patch is still being prepared. The engine drops a value whose
//! generation is older than what it plays, and a replacement at the same generation would come
//! after the value, so what a load sends has to be newer than everything sent before it.

use super::in_place_menu_actions::press_key;
use super::patch_load_silence::same_patch;
use super::*;

/// Opens the row with `key`, turns it `turns` detents, closes it, and returns the commands.
fn turn_row(runner: &mut NativeRunner, key: &str, turns: usize) -> Vec<RuntimeAudioCommand> {
    press_key(runner, key);
    let mut messages = Vec::new();
    for _ in 0..turns {
        messages.extend(turn_main(runner, 1));
    }
    messages.extend(device_input(
        runner,
        json!({ "type": "encoder_press", "id": "main" }),
    ));
    messages.extend(runner.messages_without_snapshot().unwrap());
    commands(messages)
}

fn load(runner: &mut NativeRunner, patch: Value) -> Vec<RuntimeAudioCommand> {
    let message = HostMessage::RuntimeResult {
        result: RuntimeStoreResult::LoadPresetResult {
            name: "Same".into(),
            payload: Some(patch),
        },
    };
    let mut messages = runner.drain_before_config_load(&message);
    messages.extend(runner.send(message).unwrap());
    messages.extend(runner.messages_without_snapshot().unwrap());
    commands(messages)
}

fn commands(messages: Vec<RunnerMessage>) -> Vec<RuntimeAudioCommand> {
    let sent = messages.into_iter().filter_map(|message| match message {
        RunnerMessage::AudioCommands { commands } => Some(commands),
        _ => None,
    });
    sent.flatten().collect()
}

fn full_generation(commands: &[RuntimeAudioCommand]) -> Option<u64> {
    commands.iter().find_map(|command| match command {
        RuntimeAudioCommand::SetAudioConfig { generation, .. } => Some(*generation),
        _ => None,
    })
}

#[test]
fn a_knob_turned_while_a_patch_load_is_prepared_is_newer_than_the_type_changes_before_it() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = runner.messages_with_snapshot().unwrap();
    let patch = same_patch(&runner);

    let slots = turn_row(&mut runner, "instruments.0.type", 3);
    let slots = slots.iter().filter_map(|command| match command {
        RuntimeAudioCommand::SetInstrumentSlot { generation, .. } => Some(*generation),
        _ => None,
    });
    let slots = slots.collect::<Vec<_>>();
    assert_eq!(slots.len(), 3, "each type change reaches the engine");

    let loaded = full_generation(&load(&mut runner, patch)).expect("the load's config");
    assert!(loaded > slots[2], "load {loaded}, slots {slots:?}");

    for key in [
        "instruments.0.synth.filter.cutoffHz",
        "instruments.0.mixer.pan",
        "masterVolume",
    ] {
        let sent = turn_row(&mut runner, key, 1);
        let sent = sent.iter().find_map(|command| match command {
            RuntimeAudioCommand::SetVoiceParam { generation, .. }
            | RuntimeAudioCommand::SetInstrumentMixer { generation, .. }
            | RuntimeAudioCommand::SetMasterVolume { generation, .. } => Some(*generation),
            _ => None,
        });
        assert_eq!(sent, Some(loaded), "{key}");
    }
}
