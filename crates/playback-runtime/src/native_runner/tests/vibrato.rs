use super::*;
use crate::native_runner::modulation::audio::instrument_modulation_audio_command;
use crate::native_runner::modulation::target::{classify_key, TargetValueKind};
use crate::native_runner::vibrato::NativeVibrato;

const FIELDS: [&str; 5] = [
    "vibrato.enabled",
    "vibrato.depthCents",
    "vibrato.rateHz",
    "vibrato.delayMs",
    "vibrato.phaseDeg",
];

fn vibrato_commands(messages: &[RunnerMessage]) -> Vec<(usize, String, f32)> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::AudioCommands { commands } => Some(commands),
            _ => None,
        })
        .flatten()
        .filter_map(|command| match command {
            RuntimeAudioCommand::SetVibratoParam {
                instrument_slot,
                path,
                value,
                ..
            } => Some((*instrument_slot, path.clone(), *value)),
            _ => None,
        })
        .collect()
}

fn device_step(runner: &mut NativeRunner, key: &str, delta: i32) -> Vec<RunnerMessage> {
    assert!(runner.menu.focus_item_key(key), "{key} is not in the menu");
    runner.menu.state.editing = true;
    let messages = turn_main(runner, delta);
    runner.menu.state.editing = false;
    messages
}

#[test]
fn every_internal_instrument_shows_the_vibrato_rows_and_midi_ones_do_not() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    for kind in InstrumentType::ALL {
        runner.instruments[0].kind = kind;
        runner.rebuild_menu();
        let internal = !matches!(
            kind,
            InstrumentType::None | InstrumentType::Midi | InstrumentType::MidiDrum
        );
        for field in FIELDS {
            assert_eq!(
                runner
                    .menu
                    .focus_item_key(&format!("instruments.0.{field}")),
                internal,
                "{kind:?} {field}"
            );
        }
    }
}

#[test]
fn device_edits_send_the_engine_each_vibrato_value_and_save_it() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[1].kind = InstrumentType::Pluck;
    runner.rebuild_menu();
    let _ = runner.messages_with_snapshot().unwrap();
    for field in FIELDS {
        let messages = device_step(&mut runner, &format!("instruments.1.{field}"), 1);
        let vibrato = runner.instruments[1].vibrato;
        let stored = vibrato
            .number(field)
            .unwrap_or(f64::from(u8::from(vibrato.enabled)));
        assert_eq!(
            vibrato_commands(&messages),
            [(1, field.to_string(), stored as f32)],
            "{field}"
        );
    }
    let vibrato = runner.instruments[1].vibrato;
    assert!(vibrato.enabled);
    assert!(vibrato
        .values
        .iter()
        .zip(NativeVibrato::default().values)
        .all(|(edited, default)| *edited > default));
    assert_eq!(runner.audio_revisions.revision, 0, "no slot rebuild");
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["instruments"][1]["vibrato"],
        vibrato.payload()
    );
}

#[test]
fn the_slot_config_carries_its_vibrato_to_the_engine() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].vibrato.enabled = true;
    runner.instruments[0]
        .vibrato
        .set_number("vibrato.depthCents", 45.0);
    let payload =
        super::super::instrument_audio_payload::instrument_audio_payload(&runner.instruments[0]);
    let slot: realtime_engine::synth::InstrumentSlotConfig =
        serde_json::from_value(payload).unwrap();
    assert!(slot.vibrato.enabled);
    assert_eq!(slot.vibrato.depth_cents, 45.0);
    assert_eq!(slot.vibrato.rate_centi_hz, 550.0);
}

#[test]
fn a_patch_saved_before_vibrato_loads_it_off() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].vibrato.enabled = true;
    let mut patch = runner.config_payload();
    for instrument in patch["runtimeConfig"]["instruments"]
        .as_array_mut()
        .unwrap()
    {
        instrument.as_object_mut().unwrap().remove("vibrato");
    }
    let loaded = super::super::with_added_keys(&patch);
    assert_eq!(
        loaded["runtimeConfig"]["instruments"][0]["vibrato"],
        json!({ "enabled": false, "depthCents": 20, "rateHz": 550, "delayMs": 0, "phaseDeg": 0 })
    );
}

#[test]
fn every_vibrato_row_is_a_binding_target_and_depth_and_rate_glide_under_an_lfo() {
    for field in FIELDS {
        let key = format!("instruments.3.{field}");
        assert!(supported_param_binding_key(&key), "{key}");
        let kind = classify_key(&key).unwrap().0;
        let expected = if field == "vibrato.enabled" {
            TargetValueKind::Bool
        } else {
            TargetValueKind::Numeric
        };
        assert_eq!(kind, expected, "{key}");
        assert_eq!(
            crate::native_runner::is_live_link_lfo_target_for_picker(&key),
            matches!(field, "vibrato.depthCents" | "vibrato.rateHz"),
            "{key}"
        );
    }
    assert!(matches!(
        instrument_modulation_audio_command(3, "vibrato.rateHz", &json!(612.5)),
        Some(RuntimeAudioCommand::SetVibratoParam { instrument_slot: 3, path, value, .. })
            if path == "vibrato.rateHz" && value == 612.5
    ));
    assert!(matches!(
        instrument_modulation_audio_command(3, "vibrato.enabled", &json!(true)),
        Some(RuntimeAudioCommand::SetVibratoParam { value, .. }) if value == 1.0
    ));

    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Fm;
    let mut offered = Vec::new();
    runner.rebuild_menu();
    offered_bindings(&runner.menu.browsable_root(), &mut offered);
    for field in FIELDS {
        let key = format!("instruments.0.{field}");
        assert!(
            offered.iter().any(|binding| binding.key == key),
            "{key} is offered"
        );
    }
    runner.link_lfos[0].enabled = true;
    runner.link_lfos[0].target = Some(numeric_binding(
        "instruments.0.vibrato.depthCents",
        0.0,
        100.0,
    ));
    runner.link_lfos[0].phase_pulses = 3;
    runner.transport.transport = RuntimeTransportState::Playing;
    runner.recompose_lfo_audio(false).unwrap();
    let commands = runner.outbox.drain_audio_commands();
    assert!(
        matches!(&commands[..], [RuntimeAudioCommand::SetVibratoParam { instrument_slot: 0, path, .. }] if path == "vibrato.depthCents"),
        "{commands:?}"
    );
    runner.link_lfos[0].enabled = false;
    runner.recompose_lfo_audio(false).unwrap();
    assert!(
        matches!(&runner.outbox.drain_audio_commands()[..], [RuntimeAudioCommand::SetVibratoParam { instrument_slot: 0, path, value: 20.0, .. }] if path == "vibrato.depthCents"),
        "release restores the stored Depth"
    );
}

#[test]
fn a_config_with_an_unknown_or_out_of_range_vibrato_key_is_rejected_whole() {
    for vibrato in [
        json!({ "enabled": true, "wobble": 3 }),
        json!({ "depthCents": 101 }),
        json!({ "rateHz": 49 }),
        json!({ "delayMs": 2001 }),
        json!({ "phaseDeg": 361 }),
        json!({ "enabled": "yes" }),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        let mut payload = runner.config_payload();
        payload["runtimeConfig"]["instruments"][0]["vibrato"] = vibrato;
        assert_rejected_without_byte_changes(&mut runner, payload);
    }
}
