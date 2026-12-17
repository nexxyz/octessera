use super::*;
use realtime_engine::synth::FxParamId;

const RATE_MODE: &str = "mixer.buses.0.slot1.tremolo.rateMode";
const RATE_HZ: &str = "mixer.buses.0.slot1.tremolo.rateHz";
const RATE_NOTE: &str = "mixer.buses.0.slot1.tremolo.rateNote";
const PHASE_LOCK: &str = "mixer.buses.0.slot1.tremolo.phaseLock";

fn set_bus_tremolo(runner: &mut NativeRunner, params: serde_json::Value) {
    runner.fx_buses[0].slots[0].fx_type = "tremolo".into();
    runner.fx_buses[0].slots[0].params = params;
    runner.rebuild_menu();
}

fn labels(runner: &NativeRunner) -> Vec<String> {
    runner
        .menu
        .current_siblings()
        .iter()
        .map(|item| item.label.clone())
        .collect()
}

fn sent_params(messages: &[RunnerMessage]) -> Vec<(FxParamId, f32)> {
    messages
        .iter()
        .filter_map(|message| match message {
            RunnerMessage::AudioCommands { commands } => Some(commands),
            _ => None,
        })
        .flatten()
        .filter_map(|command| match command {
            RuntimeAudioCommand::SetFxBusParam { param, value, .. } => Some((*param, *value)),
            _ => None,
        })
        .collect()
}

/// Rate Mode swaps Rate for Rate Note and Phase Lock in place, sends the mode live and leaves the
/// saved Rate alone; Rate Note shows note names and sends its clock pulses.
#[test]
pub(crate) fn rate_mode_note_shows_the_note_row_and_phase_lock() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = runner.messages_with_snapshot().unwrap();
    runner.transport.bpm = 120.0;
    set_bus_tremolo(&mut runner, json!({ "rateHz": 3.1, "depthPct": 60 }));
    assert!(runner.menu.focus_item_key(RATE_MODE));
    assert_eq!(
        labels(&runner),
        ["Type", "Rate Mode", "Rate", "Depth", "Defaults"]
    );
    assert_eq!(runner.menu.number_for_key(RATE_NOTE), None);

    runner.menu.state.editing = true;
    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 1, "id": "main" }),
    );
    assert_eq!(
        labels(&runner),
        [
            "Type",
            "Rate Mode",
            "Rate Note",
            "Phase Lock",
            "Depth",
            "Defaults"
        ]
    );
    assert_eq!(runner.fx_buses[0].slots[0].params["rateMode"], 1);
    assert_eq!(runner.fx_buses[0].slots[0].params["rateHz"], 3.1);
    assert!(sent_params(&messages).contains(&(FxParamId::RateMode, 1.0)));
    assert!(!messages.iter().any(|message| matches!(
        message,
        RunnerMessage::AudioCommands { commands }
            if commands.iter().any(|command| matches!(command, RuntimeAudioCommand::SetFxBusSlot { .. }))
    )));

    let shown = |runner: &NativeRunner| {
        let index = runner
            .menu
            .number_for_key(RATE_NOTE)
            .expect("a Rate Note row");
        crate::native_menu::format_values::format_display_value(Some(RATE_NOTE), index)
    };
    assert_eq!(shown(&runner), "1/8", "Tremolo's note default");
    assert_eq!(
        runner.menu.value_for_key(PHASE_LOCK).as_deref(),
        Some("true")
    );
    assert!(runner.menu.focus_item_key(RATE_NOTE));
    runner.menu.state.editing = true;
    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": 12, "id": "main" }),
    );
    assert_eq!(shown(&runner), "8/1");
    assert_eq!(runner.fx_buses[0].slots[0].params["rateNote"], 17);
    assert!(sent_params(&messages).contains(&(FxParamId::RatePulses, 768.0)));
}

/// Back to Hz the Rate row takes the speed the note played at the clock's tempo, so the wobble
/// keeps its speed.
#[test]
pub(crate) fn rate_mode_back_to_hz_keeps_the_speed_the_note_played() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.bpm = 90.0;
    set_bus_tremolo(
        &mut runner,
        json!({ "rateMode": 1, "rateNote": 7, "rateHz": 6.0, "depthPct": 60 }),
    );
    assert!(runner.menu.focus_item_key(RATE_MODE));
    runner.menu.state.editing = true;
    turn_main(&mut runner, -1);

    assert_eq!(runner.fx_buses[0].slots[0].params["rateMode"], 0);
    assert_eq!(
        runner.fx_buses[0].slots[0].params["rateHz"], 1.5,
        "1/4 at 90 BPM"
    );
    assert_eq!(runner.menu.number_for_key(RATE_HZ), Some(150));
    assert_eq!(runner.menu.number_for_key(PHASE_LOCK), None);
    assert_eq!(runner.menu.value_for_key(PHASE_LOCK), None);
}

#[test]
pub(crate) fn phase_lock_saves_and_sends_its_switch() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    let _ = runner.messages_with_snapshot().unwrap();
    set_bus_tremolo(
        &mut runner,
        json!({ "rateMode": 1, "rateNote": 7, "phaseLock": true }),
    );
    assert!(runner.menu.focus_item_key(PHASE_LOCK));
    runner.menu.state.editing = true;
    let messages = device_input(
        &mut runner,
        json!({ "type": "encoder_turn", "delta": -1, "id": "main" }),
    );
    assert_eq!(runner.fx_buses[0].slots[0].params["phaseLock"], false);
    assert!(sent_params(&messages).contains(&(FxParamId::PhaseLock, 0.0)));
    assert_eq!(
        runner.config_payload()["runtimeConfig"]["mixer"]["buses"][0]["slot1"]["tremolo"]
            ["phaseLock"],
        false
    );
}

/// Every LFO type, Glitch and Duck offer their Mode and swap its rows; each note row shows its
/// note default.
#[test]
pub(crate) fn every_synced_bus_fx_swaps_its_rows_and_starts_on_its_note_default() {
    let cases = [
        ("tremolo", "rateNote", "1/8"),
        ("vibrato", "rateNote", "1/4"),
        ("chorus", "rateNote", "1/1"),
        ("flanger", "rateNote", "2/1"),
        ("filter_lfo", "rateNote", "1/1"),
        ("wah", "rateNote", "1/4"),
        ("auto_pan", "rateNote", "1/2"),
        ("glitch", "sliceNote", "1/16"),
        ("duck", "releaseNote", "1/8"),
    ];
    for (fx_type, note, default) in cases {
        let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
        let mode = note.replace("Note", "Mode");
        runner.fx_buses[0].slots[0].fx_type = fx_type.into();
        runner.fx_buses[0].slots[0].params = json!({ mode.clone(): 1 });
        runner.rebuild_menu();
        let key = format!("mixer.buses.0.slot1.{fx_type}.{note}");
        let index = runner
            .menu
            .number_for_key(&key)
            .unwrap_or_else(|| panic!("{key}"));
        let shown = crate::native_menu::format_values::format_display_value(Some(&key), index);
        assert_eq!(shown, default, "{fx_type}");
        let lock = format!("mixer.buses.0.slot1.{fx_type}.phaseLock");
        assert_eq!(
            runner.menu.value_for_key(&lock).is_some(),
            note == "rateNote",
            "{fx_type}"
        );
        let mode_key = format!("mixer.buses.0.slot1.{fx_type}.{mode}");
        assert!(runner.menu.focus_item_key(&mode_key), "{fx_type}");
        runner.menu.state.editing = true;
        turn_main(&mut runner, -1);
        assert_eq!(runner.menu.number_for_key(&key), None, "{fx_type}");
        assert_eq!(runner.menu.value_for_key(&lock), None, "{fx_type}");
    }
}

/// An Aux turn on a note-mode slot's Rate turns its Rate Note, as a Delay's Time does.
#[test]
pub(crate) fn aux_rate_turns_the_rate_note_in_note_mode() {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    set_bus_tremolo(&mut runner, json!({ "rateMode": 1, "rateNote": 7 }));
    assert!(runner.menu.focus_item_key(RATE_MODE));
    let turn = runner.effective_aux_slot(0).turn.expect("Aux 1 turns Rate");
    assert_eq!(turn.key, RATE_NOTE);
}
