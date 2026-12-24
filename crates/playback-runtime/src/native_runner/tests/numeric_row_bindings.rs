use super::*;
use crate::native_runner::voice_param_rows::FM_RATIOS;

/// The FM, Plucked and Gate rows Fn+Aux pins, with the engine command each sends when modulated:
/// `None` for Gate, which only the runner reads.
const ROWS: [(&str, &str, Option<&str>); 12] = [
    ("fm", "fm.ratioFineCents", Some("fm")),
    ("fm", "fm.velocityToIndexPct", Some("fm")),
    ("fm", "fm.modShapePct", Some("fm")),
    ("fm", "fm.modMixPct", Some("fm")),
    ("pluck", "pluck.dispersionPct", Some("pluck")),
    ("pluck", "pluck.bodyAmountPct", Some("pluck")),
    ("pluck", "pluck.bodyFrequencyHz", Some("pluck")),
    ("synth", "gateMs", None),
    ("fm", "gateMs", None),
    ("pluck", "gateMs", None),
    ("midi", "gateMs", None),
    ("fm", "fm.ratio", None),
];

fn oneshot_runner(kind: &str) -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::from_wire_name(kind).unwrap();
    runner.instruments[0].note_behavior = platform_core::NoteBehavior::Oneshot;
    runner.rebuild_menu();
    runner
}

fn bind_to_aux1(runner: &mut NativeRunner, key: &str) {
    assert!(runner.menu.focus_item_key(key), "{key}");
    device_input(runner, json!({ "type": "button_fn", "pressed": true }));
    device_input(runner, json!({ "type": "encoder_press", "id": "aux1" }));
    device_input(runner, json!({ "type": "button_fn", "pressed": false }));
}

fn aux1_turn_key(runner: &NativeRunner) -> Option<&str> {
    runner.aux_bindings[0]
        .as_ref()
        .and_then(|binding| binding.turn_key.as_deref())
}

/// Moves `key` to the top of its range through a layer X slot, as a held tile at x 7 does.
pub(super) fn modulate_to_max(
    runner: &mut NativeRunner,
    binding: NativeParamBinding,
) -> Vec<RuntimeAudioCommand> {
    runner.outbox.drain_audio_commands();
    runner.layers[0].param_mods.x[0] = Some(binding);
    runner.apply_runtime_modulation(
        &[platform_core::TileTriggerIntent {
            x: 7,
            y: 0,
            degree: 0,
            kind: platform_core::TileTriggerKind::Activate,
            intensity: platform_core::DEFAULT_TILE_INTENSITY,
        }],
        0,
    );
    runner.outbox.drain_audio_commands()
}

#[test]
fn fn_aux_pins_each_numeric_row_and_the_patch_reloads_it() {
    for (kind, field, _) in ROWS {
        let key = format!("instruments.0.{field}");
        let mut runner = oneshot_runner(kind);
        let mut offered = Vec::new();
        offered_bindings(
            &runner.menu.item_for_key("aux:0:turn").expect("picker"),
            &mut offered,
        );
        assert!(
            offered.iter().any(|binding| binding.key == key),
            "{kind} picker misses {key}"
        );
        bind_to_aux1(&mut runner, &key);
        assert_eq!(aux1_turn_key(&runner), Some(key.as_str()), "{kind}");

        let mut payload = runner.config_payload();
        payload["runtimeConfig"]["xy"]["x"] = json!({
            "key": key, "kind": if field == "fm.ratio" { "enum" } else { "number" },
            "min": 0, "max": 100, "step": 1, "invert": false
        });
        let documents = split_system_patch_documents(&payload).unwrap();
        assert_eq!(
            documents.patch["runtimeConfig"]["auxBindings"]["aux1"]["turnKey"],
            key
        );
        compose_system_patch_documents(&documents.system, &documents.patch)
            .unwrap_or_else(|error| panic!("{key}: {error}"));

        let mut reloaded = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        reloaded
            .apply_store_result(RuntimeStoreResult::LoadDefaultResult {
                payload: Some(documents.patch.clone()),
            })
            .unwrap();
        assert_eq!(aux1_turn_key(&reloaded), Some(key.as_str()), "{kind}");
        assert_eq!(
            reloaded
                .xy
                .x_binding
                .as_ref()
                .map(|binding| binding.key.as_str()),
            Some(key.as_str())
        );
    }
}

#[test]
fn modulated_fm_and_pluck_rows_send_their_engine_command() {
    for (kind, field, voice) in ROWS {
        let Some(voice) = voice else {
            continue;
        };
        let key = format!("instruments.0.{field}");
        let mut runner = oneshot_runner(kind);
        let Some(crate::native_menu::NativeMenuValue::Number { min, max, .. }) =
            runner.menu.item_for_key(&key).map(|item| item.value)
        else {
            panic!("{key} is not a number row");
        };
        let commands = modulate_to_max(
            &mut runner,
            numeric_binding(&key, f64::from(min), f64::from(max)),
        );
        let sent = commands.iter().find_map(|command| match command {
            RuntimeAudioCommand::SetFmParam { path, value, .. } if voice == "fm" => {
                Some((path.clone(), *value))
            }
            RuntimeAudioCommand::SetPluckParam { path, value, .. } if voice == "pluck" => {
                Some((path.clone(), *value))
            }
            _ => None,
        });
        assert_eq!(sent, Some((field.to_string(), max as f32)), "{commands:?}");
        assert!(commands
            .iter()
            .all(|command| pi_audio_command_rejection(command).is_none()));
        assert!(!commands
            .iter()
            .any(|command| matches!(command, RuntimeAudioCommand::SetInstrumentSlot { .. })));
        assert_eq!(
            crate::native_runner::is_live_link_lfo_target_for_picker(&key),
            voice == "fm",
            "{key}: FM rows glide live, Plucked rows shape the next pluck"
        );
    }
}

#[test]
fn a_modulated_fm_ratio_rebuilds_the_voice_and_a_modulated_gate_stays_in_the_runner() {
    let mut runner = oneshot_runner("fm");
    let mut ratio = numeric_binding("instruments.0.fm.ratio", 0.0, 7.0);
    ratio.kind = "enum".into();
    ratio.options = FM_RATIOS.iter().map(|ratio| ratio.to_string()).collect();
    let commands = modulate_to_max(&mut runner, ratio);
    assert_eq!(runner.instruments[0].fm_config["ratio"], "8");
    assert!(commands
        .iter()
        .any(|command| matches!(command, RuntimeAudioCommand::SetInstrumentSlot { .. })));

    let mut runner = oneshot_runner("synth");
    let commands = modulate_to_max(
        &mut runner,
        numeric_binding("instruments.0.gateMs", 10.0, 2000.0),
    );
    assert_eq!(runner.instruments[0].gate.ms, 2000);
    assert!(!commands.iter().any(|command| matches!(
        command,
        RuntimeAudioCommand::SetInstrumentSlot { .. } | RuntimeAudioCommand::SetAudioConfig { .. }
    )));
}
