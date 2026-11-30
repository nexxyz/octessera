//! Under an external clock what follows the tempo follows the measured one, measured from the
//! first beat after the clock starts again, without a new runtime config for every bar.

use super::*;
use std::time::{Duration, Instant};

fn external_runner() -> NativeRunner {
    let mut runner = NativeRunner::new(NativeRunnerConfig::default()).unwrap();
    runner.transport.sync_source = SyncSource::External;
    runner
}

/// `pulses` clocks at `bpm` from `at`, which ends after the last.
fn clocks(runner: &mut NativeRunner, at: &mut Instant, bpm: f64, pulses: u32) {
    let pulse = Duration::from_secs_f64(60.0 / bpm / 24.0);
    for _ in 0..pulses {
        *at += pulse;
        runner.observe_external_clock_tempo_at(1, *at);
    }
}

/// A note-mode bus Delay takes the measured tempo, as the Gate and the Arp do.
#[test]
fn a_note_mode_bus_delay_follows_the_measured_clock() {
    let mut runner = external_runner();
    runner.transport.bpm = 120.0;
    runner.fx_buses[0].slots[0].fx_type = "delay".into();
    runner.fx_buses[0].slots[0].params = json!({ "timeMode": "note", "timeNote": "1/8", "timeMs": 250, "feedback": 0.35, "mixPct": 35 });
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(1, at);
    clocks(&mut runner, &mut at, 100.0, 96);

    assert_eq!(runner.fx_buses[0].slots[0].params["timeMs"], 300);
    assert!(runner
        .outbox
        .drain_audio_commands()
        .iter()
        .any(|command| matches!(
            command,
            RuntimeAudioCommand::SetFxBusParam {
                param: realtime_engine::synth::FxParamId::TimeMs,
                value,
                ..
            } if *value == 300.0
        )));
}

/// After a gap the clock's first beat sets the tempo, rather than the last bar before the gap
/// holding until a whole new bar is in.
#[test]
fn the_first_beat_after_a_clock_gap_sets_the_tempo() {
    let mut runner = external_runner();
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(1, at);
    clocks(&mut runner, &mut at, 120.0, 96);
    at += Duration::from_secs(5);
    runner.observe_external_clock_tempo_at(1, at);
    clocks(&mut runner, &mut at, 90.0, 24);
    assert_eq!(runner.clock_bpm().round(), 90.0);
}

/// A measured tempo that wanders in its low bits sends no new runtime config: the runtime's own
/// clock does not run under an external one.
#[test]
fn a_wandering_measured_tempo_sends_no_new_runtime_config() {
    let mut runner = external_runner();
    let mut messages = Vec::new();
    runner.append_runtime_config_if_changed(&mut messages);
    let mut at = Instant::now();
    runner.observe_external_clock_tempo_at(1, at);
    for bpm in [120.01, 119.98, 120.02] {
        clocks(&mut runner, &mut at, bpm, 96);
        messages.clear();
        runner.append_runtime_config_if_changed(&mut messages);
        assert!(messages.is_empty(), "{bpm}: {messages:?}");
    }
}
