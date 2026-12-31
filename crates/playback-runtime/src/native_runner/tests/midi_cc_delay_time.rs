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
    let commands = audio_commands(&runner.send(change.into()).unwrap());
    runner.catch_up_menu();
    commands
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

/// A Vibrato's Rate held by a CC while its Rate Mode is Note stays silent and unsaved, and lands
/// once a mapped Rate Mode goes back to Hz, as a bus LFO's Rate does.
#[test]
fn a_held_cc_on_an_instrument_vibrato_rate_lands_when_a_mapped_rate_mode_goes_back_to_hz() {
    let mut runner = midi_runner();
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.instruments[0].vibrato.enabled = true;
    runner.rebuild_menu();
    super::tempo_modulation::map_cc(&mut runner, 0, "instruments.0.vibrato.rateHz");
    runner.rebuild_menu();
    super::tempo_modulation::map_cc(&mut runner, 1, "instruments.0.vibrato.rateMode");
    runner.instruments[0].vibrato.by_note = true;
    let saved = runner.instruments[0].vibrato.number("vibrato.rateHz");

    let sent = send_one_cc(&mut runner, [0xB0, 1, 127]);
    assert_eq!(
        runner.instruments[0].vibrato.number("vibrato.rateHz"),
        saved
    );
    assert!(
        !sent.iter().any(|command| matches!(
            command,
            RuntimeAudioCommand::SetVoiceParam { param, .. } if *param == voice_param("vibrato.rateHz")
        )),
        "{sent:?}"
    );

    let sent = send_one_cc(&mut runner, [0xB0, 2, 0]);

    assert!(!runner.instruments[0].vibrato.by_note);
    assert_eq!(
        runner.instruments[0].vibrato.number("vibrato.rateHz"),
        Some(1200.0)
    );
    assert_eq!(sent_vibrato_rates(&sent), [1200.0], "{sent:?}");
}

fn vibrato_in_note_mode_with_ccs() -> NativeRunner {
    let mut runner = midi_runner();
    runner.instruments[0].kind = InstrumentType::Synth;
    runner.instruments[0].vibrato.enabled = true;
    runner.instruments[0]
        .vibrato
        .set_number("vibrato.rateNote", 7.0);
    runner.rebuild_menu();
    super::tempo_modulation::map_cc(&mut runner, 0, "instruments.0.vibrato.rateHz");
    runner.rebuild_menu();
    super::tempo_modulation::map_cc(&mut runner, 1, "instruments.0.vibrato.rateMode");
    runner.instruments[0].vibrato.by_note = true;
    runner.rebuild_menu();
    runner
}

fn sent_vibrato_rates(sent: &[RuntimeAudioCommand]) -> Vec<f32> {
    sent.iter()
        .filter_map(|command| match command {
            RuntimeAudioCommand::SetVoiceParam { param, value, .. }
                if *param == voice_param("vibrato.rateHz") =>
            {
                Some(*value)
            }
            _ => None,
        })
        .collect()
}

/// The menu sibling: a CC held on Rate lands when the Rate Mode menu row goes back to Hz.
#[test]
fn a_held_cc_on_an_instrument_vibrato_rate_lands_when_the_rate_mode_menu_goes_back_to_hz() {
    let mut runner = vibrato_in_note_mode_with_ccs();
    send_cc_bytes(&mut runner, &[[0xB0, 1, 127]]);
    assert_eq!(
        runner.instruments[0].vibrato.number("vibrato.rateHz"),
        Some(550.0)
    );

    super::tempo_modulation::set_menu_enum(&mut runner, "instruments.0.vibrato.rateMode", "Hz");

    assert!(!runner.instruments[0].vibrato.by_note);
    assert_eq!(
        runner.instruments[0].vibrato.number("vibrato.rateHz"),
        Some(1200.0)
    );
}

/// Back to Hz with nothing held, Rate keeps the speed its note played: a 1/4 at 120 BPM is 2 Hz,
/// sent to the engine once.
#[test]
fn a_vibrato_back_in_hz_keeps_the_rate_its_note_played_by_menu_and_by_mapped_mode() {
    let mut runner = vibrato_in_note_mode_with_ccs();
    super::tempo_modulation::set_menu_enum(&mut runner, "instruments.0.vibrato.rateMode", "Hz");
    assert_eq!(
        runner.instruments[0].vibrato.number("vibrato.rateHz"),
        Some(200.0)
    );

    let mut runner = vibrato_in_note_mode_with_ccs();
    let sent = send_one_cc(&mut runner, [0xB0, 2, 0]);
    assert!(!runner.instruments[0].vibrato.by_note);
    assert_eq!(
        runner.instruments[0].vibrato.number("vibrato.rateHz"),
        Some(200.0)
    );
    assert_eq!(sent_vibrato_rates(&sent), [200.0], "{sent:?}");
}

fn tremolo_with_a_cc_on(field: &str, params: serde_json::Value) -> NativeRunner {
    let mut runner = midi_runner();
    runner.fx_buses[0].slots[0].fx_type = "tremolo".into();
    runner.fx_buses[0].slots[0].params = params;
    runner.rebuild_menu();
    super::tempo_modulation::map_cc(
        &mut runner,
        0,
        &format!("mixer.buses.0.slot1.tremolo.{field}"),
    );
    runner
}

fn sent_fx_param(
    sent: &[RuntimeAudioCommand],
    id: realtime_engine::synth::FxParamId,
) -> Option<f32> {
    sent.iter().rev().find_map(|command| match command {
        RuntimeAudioCommand::SetFxBusParam { param, value, .. } if *param == id => Some(*value),
        _ => None,
    })
}

/// A CC on Phase Lock flips it, saves it as on or off and sends the engine the lock live.
#[test]
fn a_cc_on_phase_lock_flips_it_and_sends_the_lock() {
    let mut runner = tremolo_with_a_cc_on(
        "phaseLock",
        json!({ "rateMode": 1, "rateNote": 7, "phaseLock": true, "rateHz": 4.0 }),
    );
    let phase_lock = realtime_engine::synth::FxParamId::PhaseLock;

    let sent = send_one_cc(&mut runner, [0xB0, 1, 0]);
    assert_eq!(runner.fx_buses[0].slots[0].params["phaseLock"], false);
    assert_eq!(sent_fx_param(&sent, phase_lock), Some(0.0), "{sent:?}");

    let sent = send_one_cc(&mut runner, [0xB0, 1, 127]);
    assert_eq!(runner.fx_buses[0].slots[0].params["phaseLock"], true);
    assert_eq!(sent_fx_param(&sent, phase_lock), Some(1.0), "{sent:?}");
}

/// A CC on Phase saves whole degrees and sends the locked LFO its new offset live; in Hz mode or
/// with Phase Lock off, where Phase hides, it is not stale and still saves, as a CC on Rate Note
/// does.
#[test]
fn a_cc_on_phase_saves_and_sends_the_offset() {
    let mut runner = tremolo_with_a_cc_on(
        "phaseDeg",
        json!({ "rateMode": 1, "rateNote": 7, "rateHz": 4.0 }),
    );
    let phase = realtime_engine::synth::FxParamId::PhaseDeg;

    let sent = send_one_cc(&mut runner, [0xB0, 1, 127]);
    assert_eq!(runner.fx_buses[0].slots[0].params["phaseDeg"], 360);
    assert_eq!(sent_fx_param(&sent, phase), Some(360.0), "{sent:?}");

    runner.fx_buses[0].slots[0].params["rateMode"] = json!(0);
    runner.rebuild_menu();
    let sent = send_one_cc(&mut runner, [0xB0, 1, 0]);
    assert_eq!(runner.fx_buses[0].slots[0].params["phaseDeg"], 0);
    assert_eq!(sent_fx_param(&sent, phase), Some(0.0), "{sent:?}");

    runner.fx_buses[0].slots[0].params["rateMode"] = json!(1);
    runner.fx_buses[0].slots[0].params["phaseLock"] = json!(false);
    runner.rebuild_menu();
    let sent = send_one_cc(&mut runner, [0xB0, 1, 127]);
    assert_eq!(runner.fx_buses[0].slots[0].params["phaseDeg"], 360);
    assert_eq!(sent_fx_param(&sent, phase), Some(360.0), "{sent:?}");
}

/// A CC turning Phase Lock off hides Phase from the menu as the menu toggle does, and on shows it.
#[test]
fn a_cc_on_phase_lock_shows_and_hides_phase() {
    let mut runner = tremolo_with_a_cc_on(
        "phaseLock",
        json!({ "rateMode": 1, "rateNote": 7, "phaseLock": true }),
    );
    let phase = "mixer.buses.0.slot1.tremolo.phaseDeg";
    assert_eq!(runner.menu.number_for_key(phase), Some(270));
    send_one_cc(&mut runner, [0xB0, 1, 0]);
    assert_eq!(runner.menu.number_for_key(phase), None);
    send_one_cc(&mut runner, [0xB0, 1, 127]);
    assert_eq!(runner.menu.number_for_key(phase), Some(270));
}

/// A mapped Rate Mode going back to Hz with nothing held on Rate writes the rate its note played,
/// as a Delay's Time Mode going back to ms does.
#[test]
fn a_mapped_rate_mode_back_to_hz_keeps_the_rate_its_note_played() {
    let mut runner = tremolo_with_a_cc_on(
        "rateMode",
        json!({ "rateMode": 1, "rateNote": 7, "rateHz": 4.0, "depthPct": 60 }),
    );

    let sent = send_one_cc(&mut runner, [0xB0, 1, 0]);

    let params = &runner.fx_buses[0].slots[0].params;
    assert_eq!(params["rateMode"], 0);
    assert_eq!(params["rateHz"], 2.0, "a 1/4 at 120 BPM");
    let rate_hz = realtime_engine::synth::FxParamId::RateHz;
    assert_eq!(sent_fx_param(&sent, rate_hz), Some(2.0), "{sent:?}");
}

/// A Play FX length's sibling of the bus Delay case: a CC held on Tape Stop's Stop while the
/// Time Mode plays notes leaves Stop alone, and lands on it when the Mode goes back to ms, over
/// the note's time; a held Tape Stop gets one update carrying the final times.
#[test]
fn a_held_cc_on_a_tape_stop_stop_lands_when_time_mode_goes_back_to_ms() {
    use super::play_fx_takeover::{mapped_runner, press};
    use super::tempo_modulation::{set_menu_enum, set_menu_number};
    let tape = json!({
        "fxType": "tape_stop",
        "targetKey": "master",
        "params": { "timeMode": 1, "stopMs": 700, "stopNote": 7, "startMs": 300, "startNote": 5 }
    });
    let mut runner = mapped_runner(vec![(0, tape)]);
    runner.test_set_midi_enabled(true);
    set_menu_enum(&mut runner, "play.fx.type", "tape_stop");
    press_key(&mut runner, "midiCc.0.target.play.fx.tape_stop.stopMs");
    set_menu_number(&mut runner, "play.fx.tape_stop.timeMode", 1);
    let _ = press(&mut runner, 0);
    let stop_ms = runner.play_fx_selected.params["stopMs"];
    let _ = runner.outbox.drain_audio_commands();

    send_cc_bytes(&mut runner, &[[0xB0, 1, 127]]);

    assert_eq!(runner.play_fx_selected.params["stopMs"], stop_ms);
    let updates = |runner: &mut NativeRunner| {
        runner
            .outbox
            .drain_audio_commands()
            .into_iter()
            .filter_map(|command| match command {
                RuntimeAudioCommand::MomentaryFxUpdate { params, .. } => Some(params),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(updates(&mut runner), []);

    set_menu_number(&mut runner, "play.fx.tape_stop.timeMode", 0);

    assert_eq!(
        runner.play_fx_selected.params["stopMs"], 2_000,
        "the held CC wins over the note's 500 ms"
    );
    assert_eq!(runner.play_fx_selected.params["startMs"], 250);
    let updates = updates(&mut runner);
    assert_eq!(updates.len(), 1, "{updates:?}");
    assert_eq!(updates[0].get("stopMs"), Some(&json!(2_000)));
    assert_eq!(updates[0].get("startMs"), Some(&json!(250)));
}

/// The mapped sibling: a CC held on Tape Stop's Stop lands when a CC on its Time Mode takes it
/// back to ms.
#[test]
fn a_held_cc_on_a_tape_stop_stop_lands_when_a_mapped_time_mode_goes_back_to_ms() {
    use super::tempo_modulation::{map_cc, set_menu_enum};
    let mut runner = midi_runner();
    set_menu_enum(&mut runner, "play.fx.type", "tape_stop");
    map_cc(&mut runner, 0, "play.fx.tape_stop.stopMs");
    map_cc(&mut runner, 1, "play.fx.tape_stop.timeMode");
    send_cc_bytes(&mut runner, &[[0xB0, 2, 127]]);
    let stop_ms = runner.play_fx_selected.params["stopMs"];

    send_cc_bytes(&mut runner, &[[0xB0, 1, 127]]);
    assert_eq!(runner.play_fx_selected.params["stopMs"], stop_ms);

    send_cc_bytes(&mut runner, &[[0xB0, 2, 0]]);

    assert_eq!(runner.play_fx_selected.params["timeMode"], 0);
    assert_eq!(runner.play_fx_selected.params["stopMs"], 2_000);
    assert_eq!(runner.play_fx_selected.params["startMs"], 250);
}
