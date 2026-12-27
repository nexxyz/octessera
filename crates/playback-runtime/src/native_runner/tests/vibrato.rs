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
    for field in &FIELDS[1..] {
        assert!(
            vibrato.number(field) > NativeVibrato::default().number(field),
            "{field}"
        );
    }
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
    runner.instruments[0].vibrato.by_note = true;
    runner.instruments[0]
        .vibrato
        .set_number("vibrato.rateNote", 7.0);
    let payload = runner.instrument_audio_config(0).unwrap();
    let slot: realtime_engine::synth::InstrumentSlotConfig =
        serde_json::from_value(payload).unwrap();
    assert!(slot.vibrato.enabled);
    assert_eq!(slot.vibrato.depth_cents, 45.0);
    assert_eq!(slot.vibrato.rate_centi_hz, 550.0);
    assert_eq!(
        (slot.vibrato.rate_mode, slot.vibrato.rate_pulses),
        (1, 24.0),
        "1/4 goes out as 24 clock pulses"
    );
    assert!(slot.vibrato.phase_lock);
    let saved = &runner.config_payload()["runtimeConfig"]["instruments"][0]["vibrato"];
    assert_eq!(
        (saved["rateNote"].clone(), saved.get("ratePulses")),
        (json!(7), None)
    );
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
        NativeVibrato::default().payload()
    );
}

#[test]
fn a_vibrato_saved_before_the_note_rate_loads_in_hz_with_its_rate() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let mut patch = runner.config_payload();
    patch["runtimeConfig"]["instruments"][2]["vibrato"] = json!({
        "enabled": true, "depthCents": 30, "rateHz": 725, "delayMs": 0, "phaseDeg": 90
    });
    let loaded = super::super::with_added_keys(&patch);
    assert_eq!(
        loaded["runtimeConfig"]["instruments"][2]["vibrato"],
        json!({
            "enabled": true, "depthCents": 30, "rateHz": 725, "delayMs": 0, "phaseDeg": 90,
            "rateMode": 0, "rateNote": 3, "phaseLock": true
        })
    );
    runner.apply_config_payload(loaded).unwrap();
    let vibrato = runner.instruments[2].vibrato;
    assert!(!vibrato.by_note && vibrato.phase_lock && vibrato.enabled);
    assert_eq!(vibrato.number("vibrato.rateHz"), Some(725.0));
}

#[test]
fn rate_mode_note_shows_rate_note_and_phase_lock_under_it_and_sends_the_engine_pulses() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.instruments[0].vibrato.enabled = true;
    runner.rebuild_menu();
    let _ = runner.messages_with_snapshot().unwrap();
    let labels = |runner: &mut NativeRunner| {
        let focus = runner.menu.current_key().map(str::to_owned);
        assert!(runner.menu.focus_item_key("instruments.0.vibrato.enabled"));
        let labels = runner
            .menu
            .current_siblings()
            .iter()
            .map(|item| item.label.clone())
            .collect::<Vec<_>>();
        if let Some(focus) = focus {
            runner.menu.focus_item_key(&focus);
        }
        labels
    };
    assert_eq!(
        labels(&mut runner),
        ["Enabled", "Depth", "Rate Mode", "Rate", "Delay", "Phase"]
    );
    let messages = device_step(&mut runner, "instruments.0.vibrato.rateMode", 1);
    assert_eq!(
        vibrato_commands(&messages),
        [(0, "vibrato.rateMode".to_string(), 1.0)]
    );
    assert_eq!(
        labels(&mut runner),
        [
            "Enabled",
            "Depth",
            "Rate Mode",
            "Rate Note",
            "Phase Lock",
            "Delay",
            "Phase"
        ]
    );
    assert_eq!(
        runner.menu.current_key(),
        Some("instruments.0.vibrato.rateMode"),
        "the cursor stays on Rate Mode"
    );
    let messages = device_step(&mut runner, "instruments.0.vibrato.rateNote", 2);
    assert_eq!(
        vibrato_commands(&messages),
        [(0, "vibrato.ratePulses".to_string(), 12.0)],
        "1/8 is 12 clock pulses"
    );
    let messages = device_step(&mut runner, "instruments.0.vibrato.phaseLock", -1);
    assert_eq!(
        vibrato_commands(&messages),
        [(0, "vibrato.phaseLock".to_string(), 0.0)]
    );
    let saved = &runner.config_payload()["runtimeConfig"]["instruments"][0]["vibrato"];
    assert_eq!(
        (&saved["rateMode"], &saved["rateNote"], &saved["phaseLock"]),
        (&json!(1), &json!(5), &json!(false))
    );
    let _ = device_step(&mut runner, "instruments.0.vibrato.rateMode", -1);
    assert_eq!(
        labels(&mut runner),
        ["Enabled", "Depth", "Rate Mode", "Rate", "Delay", "Phase"]
    );
}

#[test]
fn the_rate_mode_and_phase_lock_are_binding_targets_and_a_hidden_rate_still_reads() {
    for (field, expected) in [
        ("vibrato.rateMode", TargetValueKind::Enum),
        ("vibrato.phaseLock", TargetValueKind::Bool),
        ("vibrato.rateNote", TargetValueKind::Numeric),
    ] {
        let key = format!("instruments.1.{field}");
        assert!(supported_param_binding_key(&key), "{key}");
        assert_eq!(classify_key(&key).unwrap().0, expected, "{key}");
    }
    assert!(matches!(
        instrument_modulation_audio_command(1, "vibrato.rateNote", &json!(9.4)),
        Some(RuntimeAudioCommand::SetVibratoParam { path, value, .. })
            if path == "vibrato.ratePulses" && value == 48.0
    ));
    assert!(matches!(
        instrument_modulation_audio_command(1, "vibrato.rateMode", &json!("note")),
        Some(RuntimeAudioCommand::SetVibratoParam { path, value, .. })
            if path == "vibrato.rateMode" && value == 1.0
    ));
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.instruments[1].kind = InstrumentType::Sampler;
    runner.rebuild_menu();
    assert!(runner
        .hidden_timing_item("instruments.1.vibrato.rateNote")
        .is_some_and(|item| item.label == "Rate Note"));
    assert!(runner
        .hidden_timing_item("instruments.1.vibrato.rateHz")
        .is_none());
    runner.instruments[1].vibrato.by_note = true;
    runner.rebuild_menu();
    assert!(runner
        .hidden_timing_item("instruments.1.vibrato.rateHz")
        .is_some_and(|item| item.label == "Rate"));
}

fn note_vibrato(runner: &mut NativeRunner) {
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.instruments[0].vibrato.by_note = true;
}

/// Rate Mode, Rate Note and Phase Lock follow a CC to both ends and step under a bound Aux turn,
/// a Rate Mode binding showing the rows it switches as the menu edit does.
#[test]
fn the_vibrato_rate_rows_follow_cc_and_aux_turns() {
    use super::mappable_rows::MappableRow;
    use super::mappable_rows::{assert_aux_turn_steps_row, assert_cc_moves_row_to_both_ends};
    for key in [
        "instruments.0.vibrato.rateMode",
        "instruments.0.vibrato.rateNote",
        "instruments.0.vibrato.phaseLock",
    ] {
        let row = MappableRow {
            key,
            row: key,
            setup: note_vibrato,
        };
        assert_cc_moves_row_to_both_ends(&row);
        assert_aux_turn_steps_row(&row);
    }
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
        json!({ "rateMode": 2 }),
        json!({ "rateNote": 12 }),
        json!({ "phaseLock": 1 }),
    ] {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        let mut payload = runner.config_payload();
        payload["runtimeConfig"]["instruments"][0]["vibrato"] = vibrato;
        assert_rejected_without_byte_changes(&mut runner, payload);
    }
}
