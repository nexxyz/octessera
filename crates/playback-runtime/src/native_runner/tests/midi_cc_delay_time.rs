use super::in_place_menu_actions::press_key;
use super::*;
use crate::{MidiControlChange, MidiControlChangeBatch};

fn midi_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.test_set_midi_enabled(true);
    runner
}

fn send_cc_bytes(runner: &mut NativeRunner, messages: &[[u8; 3]]) {
    let mut batch = MidiControlChangeBatch::default();
    for bytes in messages {
        batch.push(MidiControlChange::parse(bytes).expect("a Control Change"));
    }
    for change in batch {
        runner.send(change.into()).unwrap();
    }
}

#[test]
fn a_cc_on_a_note_mode_bus_delay_time_in_ms_leaves_the_synced_time_alone() {
    let mut runner = midi_runner();
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params =
        json!({ "timeMode": 0, "timeNote": 5, "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    runner.rebuild_menu();
    press_key(
        &mut runner,
        "midiCc.0.target.mixer.buses.0.slot1.delay.timeMs",
    );
    runner.fx_buses[0].slots[0].params["timeMode"] = json!(1);

    let mut sent = Vec::new();
    for value in [0, 127, 40] {
        let change = MidiControlChange::parse(&[0xB0, 1, value]).expect("a Control Change");
        sent.extend(audio_commands(&runner.send(change.into()).unwrap()));
    }

    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 250);
    assert!(
        !sent.iter().any(|command| matches!(
            command,
            RuntimeAudioCommand::SetFxBusParam { .. } | RuntimeAudioCommand::SetFxBusSlot { .. }
        )),
        "{sent:?}"
    );
}

#[test]
fn a_held_cc_on_a_bus_delay_time_lands_when_time_mode_goes_back_to_ms() {
    let mut runner = midi_runner();
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params =
        json!({ "timeMode": 0, "timeNote": 5, "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    runner.rebuild_menu();
    press_key(
        &mut runner,
        "midiCc.0.target.mixer.buses.0.slot1.delay.timeMs",
    );
    runner.fx_buses[0].slots[0].params["timeMode"] = json!(1);
    send_cc_bytes(&mut runner, &[[0xB0, 1, 127]]);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 250);

    super::tempo_modulation::set_menu_enum(&mut runner, "mixer.buses.0.slot1.delay.timeMode", "ms");

    assert_ne!(runner.fx_buses[0].slots[0].params["timeMs"], 250);
}

fn send_one_cc(runner: &mut NativeRunner, bytes: [u8; 3]) -> Vec<RuntimeAudioCommand> {
    let change = MidiControlChange::parse(&bytes).expect("a Control Change");
    audio_commands(&runner.send(change.into()).unwrap())
}

fn delay_with_time_and_mode_ccs(mode: i32) -> NativeRunner {
    let mut runner = midi_runner();
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params =
        json!({ "timeMode": 0, "timeNote": 5, "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    runner.rebuild_menu();
    super::tempo_modulation::map_cc(&mut runner, 0, "mixer.buses.0.slot1.delay.timeMs");
    runner.rebuild_menu();
    super::tempo_modulation::map_cc(&mut runner, 1, "mixer.buses.0.slot1.delay.timeMode");
    runner.fx_buses[0].slots[0].params["timeMode"] = json!(mode);
    runner
}

#[test]
fn a_held_cc_on_a_bus_delay_time_lands_when_a_mapped_time_mode_goes_back_to_ms() {
    let mut runner = delay_with_time_and_mode_ccs(1);
    send_cc_bytes(&mut runner, &[[0xB0, 1, 127]]);
    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 250);

    let sent = send_one_cc(&mut runner, [0xB0, 2, 0]);

    assert_eq!(runner.fx_buses[0].slots[0].params["timeMode"], 0);
    let held = runner.fx_buses[0].slots[0].params["timeMs"]
        .as_f64()
        .unwrap();
    assert_ne!(held, 250.0);
    assert!(
        sent.iter().any(|command| matches!(
            command,
            RuntimeAudioCommand::SetFxBusParam { param, value, .. }
                if *param == realtime_engine::synth::FxParamId::TimeMs && *value == held as f32
        )),
        "{sent:?}"
    );
}

/// A mapped Time Mode switching to note sends the delay its mode, so the engine plays the note at
/// the clock's tempo; the held CC time stays saved for a switch back.
#[test]
fn a_mapped_time_mode_switching_to_note_sends_the_mode_not_a_held_cc_time() {
    let mut runner = delay_with_time_and_mode_ccs(0);
    send_cc_bytes(&mut runner, &[[0xB0, 1, 127]]);
    let held = runner.fx_buses[0].slots[0].params["timeMs"].clone();
    assert_ne!(held, 250);

    let sent = send_one_cc(&mut runner, [0xB0, 2, 127]);

    let params = &runner.fx_buses[0].slots[0].params;
    assert_eq!(params["timeMode"], 1);
    assert_eq!(params["timeMs"], held);
    let modes: Vec<f32> = sent
        .iter()
        .filter_map(|command| match command {
            RuntimeAudioCommand::SetFxBusParam { param, value, .. }
                if *param == realtime_engine::synth::FxParamId::TimeMode =>
            {
                Some(*value)
            }
            _ => None,
        })
        .collect();
    assert_eq!(modes.last(), Some(&1.0), "{sent:?}");
}

/// A Tremolo's Rate held by a CC while its Rate Mode is Note stays silent, and lands once a
/// mapped Rate Mode goes back to Hz, as a Delay's Time does.
#[test]
fn a_held_cc_on_a_bus_lfo_rate_lands_when_a_mapped_rate_mode_goes_back_to_hz() {
    let mut runner = midi_runner();
    runner.fx_buses[0].slots[0].fx_type = "tremolo".into();
    runner.fx_buses[0].slots[0].params = json!({ "rateMode": 0, "rateHz": 4.0, "depthPct": 60 });
    runner.rebuild_menu();
    super::tempo_modulation::map_cc(&mut runner, 0, "mixer.buses.0.slot1.tremolo.rateHz");
    runner.rebuild_menu();
    super::tempo_modulation::map_cc(&mut runner, 1, "mixer.buses.0.slot1.tremolo.rateMode");
    runner.fx_buses[0].slots[0].params["rateMode"] = json!(1);

    let sent = send_one_cc(&mut runner, [0xB0, 1, 127]);
    assert_eq!(runner.fx_buses[0].slots[0].params["rateHz"], 4.0);
    assert!(
        !sent.iter().any(|command| matches!(
            command,
            RuntimeAudioCommand::SetFxBusParam { param, .. }
                if *param == realtime_engine::synth::FxParamId::RateHz
        )),
        "{sent:?}"
    );

    let sent = send_one_cc(&mut runner, [0xB0, 2, 0]);

    assert_eq!(runner.fx_buses[0].slots[0].params["rateMode"], 0);
    let held = runner.fx_buses[0].slots[0].params["rateHz"]
        .as_f64()
        .unwrap();
    assert_eq!(held, 40.0);
    assert!(
        sent.iter().any(|command| matches!(
            command,
            RuntimeAudioCommand::SetFxBusParam { param, value, .. }
                if *param == realtime_engine::synth::FxParamId::RateHz && *value == 40.0
        )),
        "{sent:?}"
    );
}
